import { useDebounceFn, useEventListener } from "@vueuse/core";
import { onScopeDispose, ref, watch } from "vue";
import type { NoteDto } from "../bindings";

type Draft = { title: string; content: string; bookId: string };
// One storage key per dirty note, so unrelated drafts aren't serialized per edit.
const prefix = "pippo:note-draft:";
const drafts = new Map<string, Draft>();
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
      if (draft) {
        drafts.set(id, draft);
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
        const draft = {
          title: title.value,
          content: content.value,
          bookId: note().bookId,
        };
        drafts.set(note().id, draft);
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
  function snapshot() {
    const { id } = note();
    // Every edit replaces this object, even after leaving and reopening a note.
    const submitted = drafts.get(id);
    return {
      id,
      title: title.value.trim(),
      content: content.value,
      discardIfUnchanged() {
        if (drafts.get(id) === submitted) discard(id);
      },
    };
  }
  return { editing, title, content, start, discard, snapshot };
}
