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
import { lastWithRole, textOf, toUiMessage } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { errorText, type TauriChatTransport } from "../transport";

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
  let stopRequested = false;
  const chat = useChat({
    generateId: () => crypto.randomUUID(),
    throttle: 50,
    transport: {
      sendMessages(request) {
        // The SDK awaits history preparation for edits before it installs
        // its active abort controller. Stop or deletion can land in that gap.
        if (disposed || stopRequested)
          throw new DOMException("Stopped", "AbortError");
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
      if (!disposed) options.onFinish();
    },
  });
  const { messages, status, error } = chat;
  const busy = computed(
    () => status.value === "submitted" || status.value === "streaming",
  );
  // Also cover SDK preparation, native persistence, reconciliation and swaps.
  const pending = ref(false);
  const locked = computed(() => pending.value || busy.value);
  const canSend = computed(() => loaded.value && !locked.value && usable.value);

  // A failed edit's retry text belongs to the attempt, not the visible exchange.
  const failedAttempt = shallowRef<UIMessage>();
  function clearError() {
    failedAttempt.value = undefined;
    chat.clearError();
  }

  function applyStored(stored: MessageDto[], attempted = failedAttempt.value) {
    const authoritative = stored.map(toUiMessage);
    // A request rejected before the first insert still needs an editable user
    // message. Never overwrite a durable question with a failed edit.
    if (attempted && !authoritative.some((m) => m.id === attempted.id))
      authoritative.push(attempted);
    messages.value = authoritative;
  }

  async function reconcile(attempted?: UIMessage) {
    try {
      const result = await commands.getMessages(id);
      if (disposed) return;
      if (result.status === "error") throw result.error;
      applyStored(result.data, attempted);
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
    try {
      interrupted = false;
      stopRequested = false;
      clearError();
      options.resetUsage();
      options.onSend();
      await chat.sendMessage({ text, messageId });
      if (disposed) return;
      const attempted = interrupted
        ? lastWithRole(messages.value, "user")
        : undefined;
      if (error.value) failedAttempt.value = attempted;
      // A replacement is atomic. Hide speculative output while waiting, but
      // reload even on Stop: the transaction may already have committed.
      if (interrupted && messageId) messages.value = previous;
      if (!interrupted) return;
      options.resetUsage();
      const settled = await awaitPersistence();
      if (disposed) return;
      if (!settled) {
        options.onReloadFailure(
          "The backend did not confirm the stop. Reload to check the saved reply.",
        );
        return;
      }
      await reconcile(attempted);
    } catch (e) {
      if (disposed) return;
      if (messageId) {
        messages.value = previous;
        await reconcile();
      }
      notifyError("Could not send the message", e);
    } finally {
      pending.value = false;
    }
  }

  function submit(text: string): boolean {
    const trimmed = text.trim();
    if (!trimmed || !canSend.value || disposed) return false;
    void guarded(trimmed);
    return true;
  }

  /** A refused edit must leave its editor and text intact. */
  function resend(user: UIMessage, text: string) {
    if (
      disposed ||
      !text.trim() ||
      !canSend.value ||
      lastWithRole(messages.value, "user")?.id !== user.id
    )
      return;
    return guarded(text, user.id);
  }

  function retry() {
    const attempted = failedAttempt.value;
    if (attempted) return resend(attempted, textOf(attempted));
  }

  function regenerate() {
    const user = lastWithRole(messages.value, "user");
    if (user) return resend(user, textOf(user));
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
    return lastWithRole(messages.value, "user");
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
    if (disposed || !user || !versions.value.some((v) => v.id === version))
      return;
    pending.value = true;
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
      pending.value = false;
    }
  }

  return {
    messages,
    status,
    error,
    failedAttempt,
    clearError,
    stop() {
      stopRequested = true;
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
