import { Channel } from "@tauri-apps/api/core";
import { createEventHook } from "@vueuse/core";
import { computed, reactive, shallowReactive } from "vue";
import {
  commands,
  type ModelRef,
  type NoteDto,
  type NoteEvent,
} from "../bindings";
import type { NotePhase, NoteProgress } from "../lib/notes";
import { notify, notifyError } from "../lib/notify";
import { errorText } from "../transport";
import { useDefaultModel } from "./useChatModel";
import { readerState } from "./useStudyState";

export type NoteJobStatus = "generating" | "done" | "cancelled" | "failed";

export type NoteJob = {
  id: string;
  requestId: string;
  bookId: string;
  title: string;
  content: string;
  sectionIds: string[];
  status: NoteJobStatus;
  stopping: boolean;
  unsaved: boolean;
  recovering: boolean;
  phase: NotePhase;
  reasoning: string;
  progress: NoteProgress | null;
  model: ModelRef;
  error: string;
  createdAt: number;
  updatedAt: number;
};

type Entry = {
  job: NoteJob;
  pendingText: string;
  // A resume replays completed checkpoints before the first section starts.
  // Keep the old partial visible until new text actually arrives.
  replay?: string;
  instructions?: string;
  pendingReasoning: string;
  timer?: ReturnType<typeof setTimeout>;
  settled: boolean;
  started: boolean;
  terminal: Promise<void>;
  resolveTerminal: () => void;
};

// Detached from components: closing a book never stops or loses its stream.
const entries = shallowReactive(new Map<string, Entry>());
const settledNotes = createEventHook<NoteDto>();
let viewedNoteId: string | null = null;

function setViewed(id: string | null) {
  viewedNoteId = id;
}

function current(noteId: string) {
  return entries.get(noteId);
}

// One trailing update per window, even under a continuous token stream.
// Lifecycle events flush synchronously; a background tab needn't paint a frame.
const NOTE_UPDATE_MS = 80;
function flushDeltas(entry: Entry) {
  clearTimeout(entry.timer);
  entry.timer = undefined;
  if (entry.pendingText) entry.job.content += entry.pendingText;
  if (entry.pendingReasoning) entry.job.reasoning += entry.pendingReasoning;
  entry.pendingText = "";
  entry.pendingReasoning = "";
}

function scheduleFlush(entry: Entry) {
  entry.timer ??= setTimeout(() => flushDeltas(entry), NOTE_UPDATE_MS);
}

function fail(entry: Entry, error: unknown) {
  if (entry.settled) return;
  flushDeltas(entry);
  entry.settled = true;
  entry.job.status = "failed";
  entry.job.error = errorText(error);
  entry.job.updatedAt = Date.now();
  entry.resolveTerminal();
}

function onEvent(entry: Entry, event: NoteEvent) {
  const { job } = entry;
  if (entry.settled) return;
  switch (event.event) {
    case "started":
      entry.started = true;
      // Stop can race native request registration. Retry once after its acknowledgement.
      if (job.stopping)
        void commands.cancelNote(job.requestId).catch((e) => {
          job.stopping = false;
          notifyError("Could not stop note generation", e);
        });
      job.title = event.title;
      job.updatedAt = Date.now();
      break;
    case "sectionStarted":
      flushDeltas(entry);
      job.phase = "waiting";
      job.reasoning = "";
      job.progress = {
        sectionId: event.sectionId,
        title: event.title,
        index: event.index,
        total: event.total,
      };
      job.updatedAt = Date.now();
      break;
    case "reasoningDelta":
      if (!event.text) return;
      entry.pendingReasoning += event.text;
      job.phase = "thinking";
      scheduleFlush(entry);
      break;
    case "textDelta":
      if (!event.text) return;
      if (entry.replay !== undefined) {
        if (!job.progress) {
          entry.replay += event.text;
          return;
        }
        job.content = entry.replay;
        entry.replay = undefined;
      }
      job.phase = "writing";
      job.reasoning = "";
      entry.pendingReasoning = "";
      entry.pendingText += event.text;
      scheduleFlush(entry);
      break;
    case "done":
    case "cancelled":
      flushDeltas(entry);
      entry.settled = true;
      job.status = event.event;
      job.updatedAt = Date.now();
      entry.resolveTerminal();
      break;
    case "error":
      fail(entry, { kind: event.kind, message: event.message });
      break;
  }
}

async function run(entry: Entry, instructions?: string, resume = false) {
  const { job } = entry;
  const channel = new Channel<NoteEvent>();
  channel.onmessage = (event) => onEvent(entry, event);
  try {
    const result = await commands.generateNote(
      {
        requestId: job.requestId,
        noteId: job.id,
        bookId: job.bookId,
        sectionIds: job.sectionIds,
        instructions: instructions?.trim() || null,
        model: job.model,
        resume,
      },
      channel,
    );
    // Invoke can beat queued deltas. Native errors also have a terminal event,
    // except when the channel itself has closed.
    if (result.status === "error" && result.error.kind === "channelClosed")
      fail(entry, result.error);
    if (!entry.settled) await entry.terminal;
  } catch (error) {
    fail(entry, error);
  }
  if (current(job.id) === entry) await reconcile(entry);
}

async function reconcile(entry: Entry, action?: "retry" | "dismiss") {
  const { job } = entry;
  if (job.recovering) return false;
  job.recovering = true;
  try {
    const stored = action
      ? await commands.recoverNote(
          job.id,
          action === "retry" ? job.content : null,
        )
      : await commands.getNote(job.id);
    if (current(job.id) !== entry) return false;
    if (stored.status === "error") throw stored.error;
    const note = stored.data;
    if (note.status === "generating") {
      throw new Error(job.error || "The final save did not finish.");
    }
    if (note.status === "done" && entry.instructions) {
      const reader = readerState(job.bookId);
      if (reader.instructions.trim() === entry.instructions.trim())
        reader.instructions = "";
    }
    await settledNotes.trigger(note);
    if (current(job.id) !== entry) return false;
    entries.delete(job.id);
    if (action) return true;
    if (
      job.status === "failed" &&
      (!entry.started || note.status !== "failed" || job.id !== viewedNoteId)
    )
      notifyError("Could not make notes", job.error);
    else if (job.status === "done" && job.id !== viewedNoteId)
      notify({
        title: "Notes ready",
        description: note.title,
        color: "success",
      });
    return true;
  } catch (error) {
    if (current(job.id) !== entry) return false;
    if (!entry.started && !job.content) {
      entries.delete(job.id);
      notifyError("Could not make notes", job.error || error);
    } else {
      job.status = "failed";
      job.stopping = false;
      job.unsaved = true;
      job.error = errorText(error);
      if (job.id !== viewedNoteId)
        notifyError("Could not confirm note save", job.error);
    }
    return false;
  } finally {
    job.recovering = false;
  }
}

async function recover(id: string, action: "retry" | "dismiss") {
  const entry = current(id);
  if (!entry?.job.unsaved) return false;
  return reconcile(entry, action);
}

function start(
  bookId: string,
  sectionIds: string[],
  instructions?: string,
  previous?: NoteDto,
): string | null {
  if (all.value.some((job) => job.bookId === bookId)) return null;
  const { defaultModel } = useDefaultModel();
  const model = previous?.model ?? defaultModel.value;
  if (!model?.model) {
    notifyError("Could not make notes", "Choose a model.");
    return null;
  }

  const now = Date.now();
  const noteId = previous?.id ?? crypto.randomUUID();
  const job = reactive<NoteJob>({
    id: noteId,
    requestId: crypto.randomUUID(),
    bookId,
    title: previous?.title ?? "New notes",
    content: previous?.content ?? "",
    sectionIds: [...sectionIds],
    status: "generating",
    stopping: false,
    unsaved: false,
    recovering: false,
    phase: "waiting",
    reasoning: "",
    progress: null,
    model,
    error: "",
    createdAt: now,
    updatedAt: now,
  });
  let resolveTerminal!: () => void;
  const terminal = new Promise<void>((resolve) => {
    resolveTerminal = resolve;
  });
  const entry: Entry = {
    job,
    replay: previous ? "" : undefined,
    instructions,
    pendingText: "",
    pendingReasoning: "",
    settled: false,
    started: false,
    terminal,
    resolveTerminal,
  };
  entries.set(noteId, entry);
  void run(entry, instructions, !!previous);
  return noteId;
}

function job(noteId: string): NoteJob | undefined {
  return current(noteId)?.job;
}

function stop(noteId: string) {
  const entry = current(noteId);
  if (entry?.job.status !== "generating") return;
  if (entry.job.stopping) return;
  entry.job.stopping = true;
  void commands.cancelNote(entry.job.requestId).catch((error) => {
    entry.job.stopping = false;
    notifyError("Could not stop note generation", error);
  });
}

function discardBook(bookId: string) {
  for (const [id, entry] of entries) {
    if (entry.job.bookId !== bookId) continue;
    clearTimeout(entry.timer);
    entry.settled = true;
    entry.resolveTerminal();
    entries.delete(id);
  }
}

const all = computed(() =>
  [...entries.values()]
    .map((entry) => entry.job)
    .sort((a, b) => b.createdAt - a.createdAt),
);

const active = computed(() =>
  all.value.filter((job) => job.status === "generating"),
);

export function useNoteJobs() {
  return {
    start,
    job,
    stop,
    retryLoad: (id: string) => recover(id, "retry"),
    dismiss: (id: string) => recover(id, "dismiss"),
    onFinished: settledNotes.on,
    discardBook,
    setViewed,
    active,
    all,
  };
}
