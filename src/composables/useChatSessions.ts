import { useChat } from "@ai-sdk/vue";
import type { UIMessage } from "ai";
import { computed, effectScope, ref, shallowReactive, watch } from "vue";
import { commands } from "../bindings";
import { lastWithRole, textOf, toUiMessage } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { errorText, TauriChatTransport } from "../transport";
import { useChatModel } from "./useChatModel";
import { useConversations } from "./useConversations";

function createSession(id: string, onIdle: () => void) {
  const { applyTitle, touch } = useConversations();
  const { model, usable, remember } = useChatModel(id);

  const transport = new TauriChatTransport(
    () => id,
    () => model.value,
    (title) => applyTitle(id, title),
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
  const { messages, status, error, clearError } = chat;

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

  watch(locked, (active) => {
    if (!active) onIdle();
  });

  function load() {
    if (loaded.value) return Promise.resolve();
    loading ??= (async () => {
      loadError.value = "";
      try {
        const result = await commands.getMessages(id);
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

  async function guarded(task: () => Promise<void>) {
    pending.value = true;
    try {
      interrupted = false;
      if (model.value) remember(model.value);
      await task();
      await transport.persisted;
      if (interrupted) {
        const stored = await commands.getMessages(id);
        if (stored.status === "ok" && stored.data.length)
          messages.value = stored.data.map(toUiMessage);
      }
    } catch (e) {
      notifyError("Could not send the message", e);
    } finally {
      pending.value = false;
    }
  }

  /** Starts a send if possible; returns false when it was refused. */
  function submit(text: string): boolean {
    const t = text.trim();
    if (!t || !canSend.value) return false;
    void guarded(async () => {
      if (error.value) clearError();
      await chat.sendMessage({ text: t });
    });
    return true;
  }

  async function resend(user: UIMessage, text: string) {
    if (!canSend.value) return;
    await guarded(async () => {
      const previous = messages.value.slice();
      if (error.value) clearError();
      try {
        await chat.sendMessage({ text, messageId: user.id });
      } catch (e) {
        messages.value = previous;
        throw e;
      }
      if (interrupted) messages.value = previous;
    });
  }

  async function regenerate() {
    const user = lastWithRole(messages.value, "user");
    if (user) await resend(user, textOf(user));
  }

  return {
    id,
    messages,
    status,
    error,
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
    regenerate,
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
  return { session, retain, release, discard, isStreaming, send };
}
