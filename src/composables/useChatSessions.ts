import { effectScope, ref, shallowReactive, shallowRef, watch } from "vue";
import { commands, type StreamEvent } from "../bindings";
import { notifyError } from "../lib/notify";
import { errorText, TauriChatTransport } from "../transport";
import { applyTitle, touch } from "./conversationState";
import { useChatModel } from "./useChatModel";
import { useChatReplies } from "./useChatReplies";
import { useDrafts } from "./useDrafts";
import { projectId, receiveReview, restoreProject } from "./useProject";
import { useProviders } from "./useProviders";
import { chatContext } from "./useStudyState";
import { effectiveThinkingFor } from "./useThinking";

function createSession(id: string, onIdle: () => void) {
  const { model, usable, remember } = useChatModel(id);
  const { providers } = useProviders();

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
        thinking: effectiveThinkingFor(
          id,
          activeModel,
          providers.value.find((p) => p.id === activeModel.providerId)?.kind,
        ),
      };
    },
    (grant, change) => receiveReview(id, grant, change),
    (counts) => {
      usage.value = counts;
    },
  );
  const loaded = ref(false);
  const loadError = ref("");
  let loading: Promise<void> | undefined;
  const { applyStored, ...replies } = useChatReplies({
    id,
    transport,
    loaded,
    usable,
    onSend() {
      if (model.value) remember(model.value);
    },
    resetUsage() {
      usage.value = undefined;
    },
    onFinish: () => touch(id),
    onReloadFailure(message) {
      loaded.value = false;
      loadError.value = message;
    },
  });

  watch(replies.locked, (active) => {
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
        applyStored(result.data);
        loaded.value = true;
      } catch (e) {
        loadError.value = errorText(e);
      } finally {
        loading = undefined;
      }
    })();
    return loading;
  }

  return { id, usage, loaded, loadError, load, ...replies };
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
  useDrafts().forget(`attempt:${id}`);
  useDrafts().forget(`edit:${id}`);
  const entry = entries.get(id);
  if (!entry) return;
  void entry.session.stop();
  dispose(id, entry);
}

function isStreaming(id: string) {
  const session = entries.get(id)?.session;
  return (
    !!session &&
    (session.busy.value || session.stopping.value || session.reconciling.value)
  );
}

/**
 * Resolves once the message is accepted (true) or refused with a notice
 * (false); the reply streams in the background.
 */
async function send(id: string, text: string) {
  if (!text.trim()) return false;
  // A tab may close while this send waits for history. Hold the session
  // until submit takes over; only deletion can invalidate it in the meantime.
  retain(id);
  const s = session(id);
  try {
    await s.load();
    if (entries.get(id)?.session !== s) return false;
    const accepted = s.submit(text);
    if (!accepted) {
      const reason = s.loadError.value
        ? s.loadError.value
        : s.locked.value
          ? "A reply is still in progress."
          : "Choose a model.";
      notifyError("Could not send the message", reason);
    }
    return accepted;
  } finally {
    if (entries.get(id)?.session === s) release(id);
  }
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
