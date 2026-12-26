import { useChat } from "@ai-sdk/vue";
import type { UIMessage } from "ai";
import {
  computed,
  onScopeDispose,
  type Ref,
  ref,
  shallowRef,
  watch,
} from "vue";
import { commands, type MessageDto, type ReplyVersionDto } from "../bindings";
import { copyTextOf, lastWithRole, textOf, toUiMessage } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { errorText, type TauriChatTransport, toChatError } from "../transport";
import { useDrafts } from "./useDrafts";

// Independent of the next draft. Never cache tool inputs, file contents or
// reasoning from an interrupted stream in web storage.
interface Attempt {
  userId: string;
  text: string;
  partial?: string;
  failure?: { kind: string; message: string };
  pending?: boolean;
  replacedReplyId?: string | null;
}

function readAttempt(key: string): Attempt | undefined {
  const raw = useDrafts().get(key);
  if (!raw) return;
  try {
    const value = JSON.parse(raw);
    if (typeof value?.userId === "string" && typeof value.text === "string")
      return value;
  } catch {
    // A damaged recovery record must not prevent opening the saved chat.
    useDrafts().forget(key);
  }
}

// A locally stopped stream cannot prove that native work finished. Never
// interpret a timeout as a successful commit or permanently lock a tab.
const STOP_GRACE_MS = 10_000;

interface ReplyOptions {
  id: string;
  transport: TauriChatTransport;
  loaded: Readonly<Ref<boolean>>;
  usable: Readonly<Ref<boolean>>;
  onSend(): void;
  resetUsage(): void;
  onFinish(): void;
  onReloadFailure(message: string): void;
}

export function useChatReplies(options: ReplyOptions) {
  const { id, transport, loaded, usable } = options;
  let disposed = false;
  onScopeDispose(() => {
    disposed = true;
  });
  let interrupted = false;
  const stopping = ref(false);
  const reconciling = ref(false);
  let sent = false;
  const chat = useChat({
    generateId: () => crypto.randomUUID(),
    throttle: 50,
    transport: {
      sendMessages(request) {
        // The SDK awaits history preparation for edits before it installs
        // its active abort controller. Stop or deletion can land in that gap.
        if (disposed || stopping.value)
          throw new DOMException("Stopped", "AbortError");
        sent = true;
        return transport.sendMessages(request);
      },
      reconnectToStream: () => transport.reconnectToStream(),
    },
    onFinish: ({ isAbort, isError, finishReason }) => {
      // A native Cancelled event finishes with "other", without an SDK abort.
      interrupted =
        isAbort ||
        isError ||
        finishReason === "other" ||
        finishReason === "interrupted";
      if (interrupted && !isError) stopping.value = true;
      if (!disposed) options.onFinish();
    },
  });
  const { messages } = chat;
  const recoveryKey = `attempt:${id}`;
  const recovery = shallowRef(readAttempt(recoveryKey));
  const error = computed(
    () =>
      chat.error.value ??
      (recovery.value?.failure && toChatError(recovery.value.failure)),
  );
  const status = computed(() => (error.value ? "error" : chat.status.value));
  const busy = computed(
    () => status.value === "submitted" || status.value === "streaming",
  );
  // Also cover SDK preparation, native persistence, reconciliation and swaps.
  const pending = ref(false);
  const locked = computed(() => pending.value || busy.value);
  const canSend = computed(() => loaded.value && !locked.value && usable.value);

  const failedAttempt = computed<UIMessage | undefined>(() => {
    const attempt = recovery.value;
    if (attempt)
      return {
        id: attempt.userId,
        role: "user",
        parts: [{ type: "text", text: attempt.text }],
      };
  });
  const failedPartial = computed(() => recovery.value?.partial);
  const unsaved = ref(false);
  const provisional = ref(false);
  const needsDecision = computed(() => unsaved.value || !!failedPartial.value);
  const canSubmit = computed(() => canSend.value && !needsDecision.value);
  const latestUser = computed(() => lastWithRole(messages.value, "user"));
  function saveAttempt(attempt: Attempt) {
    useDrafts().set(recoveryKey, JSON.stringify(attempt));
  }
  function remember(attempt: Attempt | undefined) {
    recovery.value = attempt;
    if (attempt) saveAttempt(attempt);
    else useDrafts().forget(recoveryKey);
  }
  function clearError() {
    if (
      provisional.value &&
      messages.value.at(-1)?.id === recovery.value?.userId
    )
      messages.value = messages.value.slice(0, -1);
    provisional.value = false;
    unsaved.value = false;
    if (recovery.value) remember(undefined);
    chat.clearError();
  }

  function applyStored(stored: MessageDto[]) {
    const authoritative = stored.map(toUiMessage);
    const attempt = failedAttempt.value;
    provisional.value = false;
    unsaved.value = false;
    if (attempt) {
      const user = lastWithRole(authoritative, "user");
      if (user?.id !== attempt.id) {
        // A rejected send has no row. An older exchange, if present, cannot
        // be replaced over a newer one.
        if (authoritative.some((m) => m.id === attempt.id)) clearError();
        else {
          authoritative.push(attempt);
          provisional.value = true;
          unsaved.value = true;
        }
      } else {
        unsaved.value = textOf(user) !== recovery.value?.text;
        const reply = authoritative.at(-1);
        if (!unsaved.value && reply?.role === "assistant" && recovery.value) {
          const { pending, replacedReplyId, partial } = recovery.value;
          // Stop can race a committed replacement, even after a reload timeout.
          // An approval-only receipt isn't a completed replacement.
          const replaced =
            replacedReplyId !== undefined &&
            reply.id !== replacedReplyId &&
            reply.parts.some(
              (part) => part.type === "text" && part.text.trim(),
            );
          if (pending || replaced) clearError();
          else if (partial && copyTextOf(reply).startsWith(partial))
            remember({ ...recovery.value, partial: undefined });
        }
      }
    }
    messages.value = authoritative;
  }

  async function reconcile() {
    try {
      const result = await commands.getMessages(id);
      if (disposed) return;
      if (result.status === "error") throw result.error;
      applyStored(result.data);
    } catch (e) {
      if (!disposed) options.onReloadFailure(errorText(e));
    }
  }

  async function awaitPersistence() {
    return new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => resolve(false), STOP_GRACE_MS);
      void transport.persisted.then(() => {
        clearTimeout(timer);
        resolve(true);
      });
    });
  }

  async function guarded(text: string, messageId?: string) {
    pending.value = true;
    const previous = messages.value;
    const prior = recovery.value;
    const userId = messageId ?? crypto.randomUUID();
    try {
      interrupted = false;
      sent = false;
      chat.clearError();
      recovery.value = undefined;
      // Write before submit returns and the composer or editor clears its draft.
      // A retry already has a recovery record with the same question.
      if (prior?.userId !== userId || prior.text !== text)
        saveAttempt({ userId, text, pending: true });
      options.resetUsage();
      options.onSend();
      await chat.sendMessage(
        messageId
          ? { text, messageId }
          : {
              id: userId,
              role: "user",
              parts: [{ type: "text", text }],
            },
      );
      if (disposed) return;
      // The SDK may return before onFinish when Stop cancels preparation.
      if (!interrupted && (sent || !stopping.value)) {
        remember(undefined);
        provisional.value = false;
        unsaved.value = false;
        return;
      }
      reconciling.value = true;
      options.resetUsage();
      const reply = messages.value.at(-1);
      const partial =
        reply?.role === "assistant" && reply.id !== previous.at(-1)?.id
          ? copyTextOf(reply)
          : "";
      const failure = chat.error.value && toChatError(chat.error.value);
      const original = messageId ? lastWithRole(previous, "user") : undefined;
      // Failed replacements never change the saved exchange. Keep attempted
      // wording and any partial output separately, including across tab close.
      if (
        failure ||
        !original ||
        textOf(original) !== text ||
        prior ||
        partial
      ) {
        remember({
          userId,
          text,
          partial:
            partial || (prior?.text === text ? prior.partial : undefined),
          failure: failure && { kind: failure.kind, message: failure.message },
          replacedReplyId:
            !failure && messageId
              ? previous.at(-1)?.role === "assistant"
                ? previous.at(-1)?.id
                : null
              : undefined,
        });
      } else remember(undefined);
      if (messageId) messages.value = previous;
      const settled = !sent || (await awaitPersistence());
      if (disposed) return;
      if (!settled) {
        options.onReloadFailure(
          "The backend did not confirm the stop. Reload to check the saved reply.",
        );
        return;
      }
      await reconcile();
    } catch (e) {
      if (disposed) return;
      const failure = toChatError(e);
      remember({
        userId,
        text,
        failure: { kind: failure.kind, message: failure.message },
      });
      reconciling.value = true;
      if (messageId) messages.value = previous;
      await reconcile();
    } finally {
      stopping.value = false;
      reconciling.value = false;
      pending.value = false;
    }
  }

  function submit(text: string): boolean {
    const trimmed = text.trim();
    if (!trimmed || !canSubmit.value || disposed) return false;
    void guarded(trimmed);
    return true;
  }

  function canResend(user: UIMessage) {
    return (
      !disposed &&
      canSend.value &&
      user.role === "user" &&
      latestUser.value?.id === user.id
    );
  }

  /** A refused edit must leave its editor and text intact. */
  function resend(user: UIMessage, text: string) {
    if (!text.trim() || !canResend(user)) return;
    return guarded(text, user.id);
  }

  function retry() {
    const attempted = failedAttempt.value;
    if (attempted) return resend(attempted, textOf(attempted));
  }

  function regenerate() {
    const user = latestUser.value;
    if (user && !needsDecision.value) return resend(user, textOf(user));
  }

  const versions = shallowRef<ReplyVersionDto[]>([]);
  const versionsError = ref("");
  const versionsRequest = ref(0);
  function reloadVersions() {
    versionsRequest.value++;
  }
  const exchange = computed(() => {
    if (
      !loaded.value ||
      locked.value ||
      messages.value.at(-1)?.role !== "assistant"
    )
      return;
    return latestUser.value;
  });
  watch([exchange, versionsRequest], async ([user], _, cleanup) => {
    let current = true;
    cleanup(() => {
      current = false;
    });
    versions.value = [];
    versionsError.value = "";
    if (!user) return;
    try {
      const result = await commands.replyVersions(id, user.id);
      if (!current) return;
      if (result.status === "error") throw result.error;
      versions.value = result.data;
    } catch (e) {
      if (current) versionsError.value = errorText(e);
    }
  });

  async function restoreReply(version: string) {
    const user = exchange.value;
    if (
      disposed ||
      needsDecision.value ||
      !user ||
      !versions.value.some((v) => v.id === version)
    )
      return;
    pending.value = true;
    reconciling.value = true;
    try {
      const result = await commands.restoreReply(id, user.id, version);
      if (disposed) return;
      if (result.status === "error") throw result.error;
      clearError();
      options.resetUsage();
      applyStored(result.data);
    } catch (e) {
      if (disposed) return;
      notifyError("Could not restore reply", e);
      // The swap and the command's transcript read can fail independently.
      await reconcile();
    } finally {
      reconciling.value = false;
      pending.value = false;
    }
  }

  return {
    messages,
    status,
    error,
    failedAttempt,
    failedPartial,
    provisional,
    unsaved,
    needsDecision,
    canSubmit,
    canResend,
    clearError,
    stopping,
    reconciling,
    stop() {
      if (!pending.value || stopping.value || reconciling.value) return;
      stopping.value = true;
      return chat.stop();
    },
    busy,
    locked,
    canSend,
    submit,
    resend,
    retry,
    regenerate,
    versions,
    versionsError,
    reloadVersions,
    restoreReply,
    applyStored,
  };
}
