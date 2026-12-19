import { useChat } from "@ai-sdk/vue";
import type { UIMessage } from "ai";
import {
  computed,
  effectScope,
  ref,
  shallowReactive,
  shallowRef,
  watch,
} from "vue";
import { commands, type StreamEvent } from "../bindings";
import { lastWithRole, textOf, toUiMessage } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { errorText, TauriChatTransport } from "../transport";
import { applyTitle, touch } from "./conversationState";
import { useChatModel } from "./useChatModel";
import { projectId, receiveReview, restoreProject } from "./useProject";
import { chatContext } from "./useStudyState";
import { thinkingFor } from "./useThinking";

function createSession(id: string, onIdle: () => void) {
  const { model, usable, remember } = useChatModel(id);

  const usage = shallowRef<Extract<StreamEvent, { event: "usage" }>>();
  const transport = new TauriChatTransport(
    () => id,
    () => model.value,
    (title) => applyTitle(id, title),
    (activeModel) => {
      const context = chatContext(id);
      return {
        library: context.library,
        source: context.attachment?.source ?? null,
        projectId: projectId(id),
        thinking: thinkingFor(id, activeModel),
      };
    },
    (grant, change) => receiveReview(id, grant, change),
    (counts) => {
      usage.value = counts;
    },
  );
  let interrupted = false;
  const chat = useChat({
    generateId: () => crypto.randomUUID(),
    throttle: 50,
    transport,
    onFinish: ({ isAbort, isError }) => {
      interrupted = isAbort || isError;
      touch(id);
    },
  });
  const { messages, status, error } = chat;
  // A failed replacement leaves the original exchange in the transcript.
  // Retry and the editor need the attempted question, not that original.
  const failedAttempt = shallowRef<UIMessage>();
  function clearError() {
    failedAttempt.value = undefined;
    chat.clearError();
  }

  const loaded = ref(false);
  const loadError = ref("");
  let loading: Promise<void> | undefined;
  // True from accepting a send until its stream settles, so a session is
  // never disposed in the gaps where status is still "ready".
  const pending = ref(false);

  const busy = computed(
    () => status.value === "submitted" || status.value === "streaming",
  );
  const locked = computed(() => busy.value || pending.value);
  const canSend = computed(() => loaded.value && !locked.value && usable.value);
  const versions = ref<string[]>([]);
  const versionsError = ref("");
  const versionsRequest = ref(0);
  function reloadVersions() {
    versionsRequest.value++;
  }
  watch(
    () =>
      [
        loaded.value,
        locked.value,
        messages.value.at(-1)?.id,
        versionsRequest.value,
      ] as const,
    async ([ready, active], _, cleanup) => {
      let current = true;
      cleanup(() => {
        current = false;
      });
      versions.value = [];
      versionsError.value = "";
      const user = lastWithRole(messages.value, "user");
      if (
        !ready ||
        active ||
        !user ||
        messages.value.at(-1)?.role !== "assistant"
      )
        return;
      try {
        const result = await commands.replyVersions(id, user.id);
        if (!current) return;
        if (result.status === "error") throw result.error;
        versions.value = result.data;
      } catch (e) {
        if (current) versionsError.value = errorText(e);
      }
    },
  );
  async function restoreReply(version: string) {
    const user = lastWithRole(messages.value, "user");
    if (!user || locked.value || !versions.value.includes(version)) return;
    pending.value = true;
    try {
      const r = await commands.restoreReply(id, user.id, version);
      if (r.status === "error") throw r.error;
      messages.value = r.data.map(toUiMessage);
      usage.value = undefined;
      clearError();
    } catch (e) {
      notifyError("Could not restore reply", e);
    } finally {
      pending.value = false;
    }
  }

  watch(locked, (active) => {
    if (!active) onIdle();
  });

  function load() {
    if (loaded.value) return Promise.resolve();
    loading ??= (async () => {
      loadError.value = "";
      try {
        const [result] = await Promise.all([
          commands.getMessages(id),
          restoreProject(id),
        ]);
        if (result.status === "error") throw result.error;
        messages.value = result.data.map(toUiMessage);
        loaded.value = true;
      } catch (e) {
        loadError.value = errorText(e);
      } finally {
        loading = undefined;
      }
    })();
    return loading;
  }

  async function guarded(text: string, messageId?: string) {
    pending.value = true;
    usage.value = undefined;
    const previous = messages.value;
    try {
      interrupted = false;
      clearError();
      if (model.value) remember(model.value);
      await chat.sendMessage({ text, messageId });
      const attempted = interrupted
        ? lastWithRole(messages.value, "user")
        : undefined;
      if (error.value) failedAttempt.value = attempted;
      if (interrupted && messageId) messages.value = previous;
      await transport.persisted;
      if (interrupted) {
        const stored = await commands.getMessages(id);
        if (stored.status === "error") {
          notifyError("Could not reload the conversation", stored.error);
          return;
        }
        const authoritative = stored.data.map(toUiMessage);
        // Even a retry can fail before the first insert. Only keep a local
        // question when there isn't a durable version of that same ID.
        if (attempted && !authoritative.some((m) => m.id === attempted.id))
          authoritative.push(attempted);
        messages.value = authoritative;
      }
    } catch (e) {
      if (messageId) messages.value = previous;
      notifyError("Could not send the message", e);
    } finally {
      pending.value = false;
    }
  }

  /** Starts a send if possible; returns false when it was refused. */
  function submit(text: string): boolean {
    const t = text.trim();
    if (!t || !canSend.value) return false;
    void guarded(t);
    return true;
  }

  /** A refused edit must leave its editor and text intact. */
  function resend(user: UIMessage, text: string) {
    if (!canSend.value || lastWithRole(messages.value, "user")?.id !== user.id)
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

  return {
    id,
    messages,
    usage,
    status,
    error,
    failedAttempt,
    clearError,
    stop: chat.stop,
    loaded,
    loadError,
    load,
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
  };
}

export type ChatSession = ReturnType<typeof createSession>;

type Entry = {
  session: ChatSession;
  scope: ReturnType<typeof effectScope>;
  holders: number;
};

// Reactive so isStreaming() updates when sessions appear or go away.
const entries = shallowReactive(new Map<string, Entry>());

function dispose(id: string, entry: Entry) {
  if (entries.get(id) !== entry) return;
  entries.delete(id);
  entry.scope.stop();
}

function disposeIfIdle(id: string) {
  const entry = entries.get(id);
  if (entry && entry.holders === 0 && !entry.session.locked.value) {
    dispose(id, entry);
  }
}

function session(id: string): ChatSession {
  const existing = entries.get(id);
  if (existing) return existing.session;
  // Detached, so the stream outlives whichever component asked first.
  const scope = effectScope(true);
  const s = scope.run(() => createSession(id, () => disposeIfIdle(id)));
  if (!s) throw new Error("session scope is inactive");
  entries.set(id, { session: s, scope, holders: 0 });
  void s.load();
  return s;
}

function retain(id: string) {
  session(id);
  const entry = entries.get(id);
  if (entry) entry.holders++;
}

function release(id: string) {
  const entry = entries.get(id);
  if (!entry) return;
  entry.holders = Math.max(0, entry.holders - 1);
  disposeIfIdle(id);
}

function discard(id: string) {
  const entry = entries.get(id);
  if (!entry) return;
  void entry.session.stop();
  dispose(id, entry);
}

function isStreaming(id: string) {
  return entries.get(id)?.session.busy.value ?? false;
}

/**
 * Resolves once the message is accepted (true) or refused with a notice
 * (false); the reply streams in the background.
 */
async function send(id: string, text: string) {
  if (!text.trim()) return false;
  const s = session(id);
  await s.load();
  const accepted = s.submit(text);
  if (!accepted) {
    const reason = s.loadError.value
      ? s.loadError.value
      : s.locked.value
        ? "A reply is still in progress."
        : "Choose a model.";
    notifyError("Could not send the message", reason);
  }
  disposeIfIdle(id);
  return accepted;
}

export function useChatSessions() {
  return {
    session,
    retain,
    release,
    discard,
    isStreaming,
    send,
    peek: (id: string) => entries.get(id)?.session,
  };
}
