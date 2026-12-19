import {
  computed,
  onScopeDispose,
  type Ref,
  ref,
  shallowReactive,
  shallowRef,
  toRaw,
  watch,
} from "vue";
import { commands, type NoteDto, type NoteSummary } from "../bindings";
import { notifyError } from "../lib/notify";
import { errorText } from "../transport";
import { useLibrary } from "./useLibrary";
import { hasNoteDraft, isSavingNote, onNoteSaved } from "./useNoteDraft";
import { type NoteJob, useNoteJobs } from "./useNoteJobs";
import { useStudyNavigation } from "./useStudyNavigation";
import { forgetNoteContext } from "./useStudyState";

function fromJob(job: NoteJob): NoteDto {
  return {
    id: job.id,
    bookId: job.bookId,
    title: job.title,
    // Keep token updates local to the note body, not the reader workspace.
    get content() {
      return job.content;
    },
    sectionIds: job.sectionIds,
    status: "generating",
    error: job.error || null,
    model: job.model,
    createdAt: job.createdAt,
    updatedAt: job.updatedAt,
    resumable: false,
  };
}

function summary(note: NoteDto): NoteSummary {
  const { id, bookId, title, status, updatedAt } = note;
  return { id, bookId, title, status, updatedAt: updatedAt ?? Date.now() };
}

/** The keyed book workspace owns selection, never the PDF stage or its position. */
export function useBookNotes(bookId: string, activeNoteId: Ref<string | null>) {
  const { refreshNoteCount } = useLibrary();
  const { ask } = useStudyNavigation();
  const jobs = useNoteJobs();
  const notes = shallowReactive(new Map<string, NoteSummary>());
  const stored = shallowRef<NoteDto | null>(null);
  const noteError = ref("");
  const editRequest = ref<string | null>(null);
  const editing = ref(false);
  const activeJob = computed(() =>
    activeNoteId.value ? jobs.job(activeNoteId.value) : undefined,
  );
  const activeNote = computed(() =>
    activeJob.value
      ? fromJob(activeJob.value)
      : stored.value?.id === activeNoteId.value
        ? stored.value
        : null,
  );
  const allNotes = computed(() => {
    const merged = new Map(notes);
    for (const job of jobs.all.value) {
      // Even a terminal job is locked until the persisted snapshot arrives.
      if (job.bookId === bookId)
        merged.set(job.id, {
          id: job.id,
          bookId,
          title: job.title,
          updatedAt: job.updatedAt,
          status: "generating",
        });
    }
    return [...merged.values()].sort((a, b) => b.updatedAt - a.updatedAt);
  });

  let disposed = false;
  let loadVersion = 0;
  onScopeDispose(() => {
    disposed = true;
    loadVersion++;
    jobs.setViewed(null);
  });
  const removed = new Set<string>();
  async function loadNotes() {
    try {
      const result = await commands.listNotes(bookId);
      if (disposed) return;
      if (result.status === "error") throw result.error;
      // A create, save, deletion or finished job can overtake this first list.
      for (const note of result.data) {
        if (!notes.has(note.id) && !removed.has(note.id))
          notes.set(note.id, note);
      }
    } catch (error) {
      if (!disposed) notifyError("Could not load notes", error);
    }
  }
  function onDeleted(id: string) {
    removed.add(id);
    notes.delete(id);
    void refreshNoteCount(bookId);
    forgetNoteContext(id);
    if (activeNoteId.value === id) activeNoteId.value = null;
  }
  function show(note: NoteDto) {
    loadVersion++;
    noteError.value = "";
    stored.value = note;
  }
  async function loadActive() {
    const id = activeNoteId.value;
    const version = ++loadVersion;
    stored.value = null;
    noteError.value = "";
    if (!id || jobs.job(id)) return;
    try {
      const result = await commands.getNote(id);
      if (version !== loadVersion) return;
      if (result.status === "error") {
        if (result.error.kind === "notFound") {
          onDeleted(id);
          return;
        }
        throw result.error;
      }
      show(result.data);
    } catch (e) {
      if (version === loadVersion) noteError.value = errorText(e);
    }
  }
  watch(
    activeNoteId,
    (id) => {
      jobs.setViewed(id);
      editing.value = false;
      if (editRequest.value !== id) editRequest.value = null;
      if (!id || stored.value?.id !== id) void loadActive();
    },
    { immediate: true, flush: "sync" },
  );
  watch(activeJob, (job, previous) => {
    if (job) {
      // Never unlock the pre-resume snapshot on failure to reload a job.
      loadVersion++;
      stored.value = null;
      noteError.value = "";
    } else if (previous?.id === activeNoteId.value && !stored.value)
      void loadActive();
  });
  jobs.onFinished((note) => {
    if (note.bookId !== bookId) return;
    notes.set(note.id, summary(note));
    if (activeNoteId.value === note.id) show(note);
  });
  onNoteSaved(({ note, content }) => {
    if (note.bookId !== bookId) return;
    notes.set(note.id, note);
    if (activeNoteId.value !== note.id) return;
    if (stored.value?.id === note.id) {
      show({
        ...stored.value,
        ...note,
        content,
        error: null,
        resumable: false,
      });
    } else void loadActive();
  });
  function selectNote(id: string, edit = false) {
    editRequest.value = edit ? id : null;
    activeNoteId.value = id;
  }
  let creating = false;
  async function createNote() {
    if (creating) return;
    creating = true;
    const selection = activeNoteId.value;
    try {
      const result = await commands.createNote(bookId);
      if (result.status === "error") throw result.error;
      void refreshNoteCount(bookId);
      if (disposed) return;
      const note = result.data;
      notes.set(note.id, summary(note));
      if (selection !== activeNoteId.value) return;
      show(note);
      selectNote(note.id, true);
    } catch (error) {
      notifyError("Could not create note", error);
    } finally {
      creating = false;
    }
  }

  // Summaries have no body. Read only the selected menu's note, not the entire
  // library. Keep the checked summary identity, not another copy of the text.
  const checked = shallowRef<NoteSummary | null>(null);
  let menuVersion = 0;
  function available(id: string) {
    return (
      !jobs.job(id) &&
      !isSavingNote(id) &&
      !hasNoteDraft(id) &&
      !(
        activeNoteId.value === id &&
        (editing.value || editRequest.value === id)
      )
    );
  }
  function canAsk(note: NoteDto | NoteSummary) {
    return (
      note.status !== "generating" &&
      ("content" in note ? /\S/.test(note.content) : checked.value === note) &&
      available(note.id)
    );
  }
  async function checkMenu(note: NoteSummary, open: boolean) {
    const version = ++menuVersion;
    checked.value = null;
    if (
      !open ||
      note.id === activeNoteId.value ||
      note.status === "generating" ||
      !available(note.id)
    )
      return;
    try {
      const result = await commands.getNote(note.id);
      if (disposed || version !== menuVersion) return;
      if (result.status === "error") throw result.error;
      if (canAsk(result.data) && notes.get(note.id) === toRaw(note))
        checked.value = toRaw(note);
    } catch (error) {
      if (!disposed && version === menuVersion)
        notifyError("Could not check note", error);
    }
  }
  function askable(id: string) {
    const note = id === activeNoteId.value ? activeNote.value : notes.get(id);
    return note && canAsk(note) ? note : null;
  }
  function askNote(id: string) {
    const note = askable(id);
    if (note) void ask(bookId, note.title, { kind: "note", id });
  }
  return {
    activeNote,
    activeJob,
    allNotes,
    editing,
    editRequest,
    noteError,
    loadNotes,
    loadActive,
    selectNote,
    createNote,
    onDeleted,
    noteActions: { askable, askNote, checkMenu },
  };
}
export type NoteActions = {
  askable(id: string): NoteSummary | NoteDto | null;
  askNote(id: string): void;
  checkMenu(note: NoteSummary, open: boolean): Promise<void>;
};
