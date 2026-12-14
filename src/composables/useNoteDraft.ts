import { ref, watch } from "vue";
import type { NoteDto } from "../bindings";

type Draft = { title: string; content: string; bookId: string };
const drafts = new Map<string, Draft>();
export function discardBookDrafts(bookId: string) {
  for (const [id, d] of drafts) if (d.bookId === bookId) drafts.delete(id);
}
export function useNoteDraft(note: () => NoteDto) {
  const editing = ref(false),
    title = ref(""),
    content = ref("");
  watch(
    () => note().id,
    (id) => {
      editing.value = false;
      const draft = drafts.get(id);
      if (draft) {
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
      if (editing.value)
        drafts.set(note().id, {
          title: title.value,
          content: content.value,
          bookId: note().bookId,
        });
    },
    { flush: "sync" },
  );
  function start() {
    title.value = note().title;
    content.value = note().content;
    editing.value = true;
  }
  function discard(id = note().id) {
    drafts.delete(id);
    if (id === note().id) editing.value = false;
  }
  return { editing, title, content, start, discard };
}
