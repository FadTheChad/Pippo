import { createEventHook, useDebounceFn, useEventListener } from "@vueuse/core";
import { computed, onScopeDispose, ref, shallowReactive, watch } from "vue";
import { commands, type NoteDto, type NoteSummary } from "../bindings";

type Draft = { title: string; content: string; bookId: string };
// One storage key per dirty note, so unrelated drafts aren't serialized per edit.
const prefix = "pippo:note-draft:";
const drafts = new Map<string, Draft>();
const dirtyIds = shallowReactive(new Set<string>());
let indexed = false;
function storedDraftIds() {
  if (!indexed) {
    indexed = true;
    try {
      for (const key of Object.keys(localStorage)) {
        if (key.startsWith(prefix)) dirtyIds.add(key.slice(prefix.length));
      }
    } catch {
      /* keep using the in-memory drafts */
    }
  }
  return dirtyIds;
}
const savingIds = shallowReactive(new Set<string>());
const saved = createEventHook<{ note: NoteSummary; content: string }>();
export const onNoteSaved = saved.on;
export function isSavingNote(id: string) {
  return savingIds.has(id);
}
export function hasNoteDraft(id: string) {
  return storedDraftIds().has(id);
}
function stored(id: string) {
  try {
    const raw = localStorage.getItem(prefix + id);
    if (!raw) return;
    const d: Draft = JSON.parse(raw);
    if (
      typeof d.title === "string" &&
      typeof d.content === "string" &&
      typeof d.bookId === "string"
    )
      return d;
  } catch {
    /* use memory if storage is unavailable */
  }
}
function clear(id: string) {
  drafts.delete(id);
  dirtyIds.delete(id);
  try {
    localStorage.removeItem(prefix + id);
  } catch {
    /* storage unavailable */
  }
}
export function discardBookDrafts(bookId: string) {
  for (const [id, d] of drafts) if (d.bookId === bookId) clear(id);
  try {
    for (const key of Object.keys(localStorage).filter((k) =>
      k.startsWith(prefix),
    )) {
      const id = key.slice(prefix.length);
      if (stored(id)?.bookId === bookId) clear(id);
    }
  } catch {
    /* storage unavailable */
  }
}
export function useNoteDraft(note: () => NoteDto) {
  const editing = ref(false),
    title = ref(""),
    content = ref("");
  const saving = computed(() => isSavingNote(note().id));
  const dirty = computed(
    () =>
      editing.value &&
      (title.value !== note().title || content.value !== note().content),
  );
  const persist = useDebounceFn(
    (id: string) => {
      // The book or draft may have been discarded since the last keystroke.
      const draft = drafts.get(id);
      if (!draft) return;
      try {
        localStorage.setItem(prefix + id, JSON.stringify(draft));
      } catch {
        /* in-memory draft survives tab switches */
      }
    },
    350,
    { maxWait: 2000 },
  );
  useEventListener(window, "pagehide", persist.flush);
  onScopeDispose(persist.flush);
  watch(
    [() => note().id, () => note().status === "generating"],
    ([id, generating]) => {
      persist.flush();
      editing.value = false;
      if (generating) return;
      const draft = drafts.get(id) ?? stored(id);
      if (!draft) dirtyIds.delete(id);
      if (draft) {
        if (
          !saving.value &&
          draft.title === note().title &&
          draft.content === note().content
        ) {
          clear(id);
          return;
        }
        drafts.set(id, draft);
        dirtyIds.add(id);
        title.value = draft.title;
        content.value = draft.content;
        editing.value = true;
      }
    },
    { immediate: true, flush: "sync" },
  );
  watch(
    [title, content],
    () => {
      if (editing.value) {
        // Reverting while a save is pending is still a change to that submission.
        if (!dirty.value && !saving.value) {
          persist.cancel();
          clear(note().id);
          return;
        }
        const draft = {
          title: title.value,
          content: content.value,
          bookId: note().bookId,
        };
        drafts.set(note().id, draft);
        dirtyIds.add(note().id);
        persist(note().id);
      }
    },
    { flush: "sync" },
  );
  function start() {
    if (editing.value || note().status === "generating") return;
    title.value = note().title;
    content.value = note().content;
    editing.value = true;
  }
  function discard(id = note().id) {
    clear(id);
    if (id === note().id) {
      persist.cancel();
      editing.value = false;
    }
  }
  // A save can outlive this editor. Publish its canonical summary to the
  // current workspace even if the submitting component has since unmounted.
  onNoteSaved(({ note: savedNote }) => {
    if (savedNote.id === note().id && !drafts.has(savedNote.id)) {
      persist.cancel();
      editing.value = false;
    }
  });
  async function save() {
    const { id } = note();
    const submitted = drafts.get(id);
    const submittedTitle = title.value.trim();
    const submittedContent = content.value;
    if (!submittedTitle || savingIds.has(id)) return;
    savingIds.add(id);
    try {
      const result = await commands.saveNote(
        id,
        submittedTitle,
        submittedContent,
      );
      if (result.status === "error") throw result.error;
      if (drafts.get(id) === submitted) clear(id);
      await saved.trigger({ note: result.data, content: submittedContent });
    } finally {
      savingIds.delete(id);
    }
  }
  return { editing, dirty, saving, title, content, start, discard, save };
}
