import { useLocalStorage } from "@vueuse/core";
import { reactive } from "vue";
import type { LibraryScope, StudySource } from "../bindings";
import type { NoteSelection } from "../lib/notes";

export const libraryDefault = useLocalStorage<"off" | "all">(
  "pippo:library-default",
  "off",
);
export const noteDefault = useLocalStorage<"section" | "book">(
  "pippo:note-default",
  "section",
);
type Attachment = { bookId: string; label: string; source: StudySource };
type Context = { library: LibraryScope; attachment?: Attachment };
const saved = useLocalStorage<Record<string, Context>>(
  "pippo:chat-sources",
  {},
);
const drafts = reactive(new Map<string, Context>());
function normalize(c: Context | undefined): Context {
  if (
    !c ||
    !["all", "off", "selected"].includes(c.library?.mode) ||
    (c.library.mode === "selected" && !Array.isArray(c.library.books))
  )
    return {
      library: { mode: libraryDefault.value === "all" ? "all" : "off" },
    };
  return c;
}
export function hasDraftContext(key: string) {
  return drafts.has(key);
}
export function chatContext(id: string): Context {
  return normalize(id.startsWith("new:") ? drafts.get(id) : saved.value[id]);
}
export function setContext(id: string, context: Context) {
  if (id.startsWith("new:")) drafts.set(id, context);
  else saved.value[id] = context;
}
export function forgetNoteContext(id: string) {
  for (const [key, c] of [...Object.entries(saved.value), ...drafts])
    if (c.attachment?.source.kind === "note" && c.attachment.source.id === id)
      setContext(key, { library: c.library });
}
export function forgetContext(id: string) {
  drafts.delete(id);
  delete saved.value[id];
}
export function promoteContext(from: string, to: string) {
  setContext(to, chatContext(from));
  forgetContext(from);
}

type ReaderState = {
  sectionId: string | null;
  noteId: string | null;
  beforeDraft: string | null;
  selection: NoteSelection;
  instructions: string;
  page: number | null;
  navigation: number;
  followSection: boolean;
  split: boolean;
  railCollapsed: boolean;
  treeScroll: number;
  notesScroll: number;
  expanded: string[] | null;
};
const readers = reactive(new Map<string, ReaderState>());
export function readerState(id: string) {
  if (!readers.has(id))
    readers.set(id, {
      sectionId: null,
      noteId: null,
      beforeDraft: null,
      selection: { wholeBook: noteDefault.value === "book", sectionIds: [] },
      instructions: "",
      page: null,
      navigation: 0,
      followSection: noteDefault.value !== "book",
      split: false,
      railCollapsed: false,
      treeScroll: 0,
      notesScroll: 0,
      expanded: null,
    });
  const state = readers.get(id);
  if (!state) throw new Error("Missing reader state");
  return state;
}
export function forgetBookContext(id: string) {
  try {
    localStorage.removeItem(`pippo:reading:${id}`);
  } catch {
    /* storage unavailable */
  }
  readers.delete(id);
  for (const [key, c] of [...Object.entries(saved.value), ...drafts]) {
    if (c.library.mode === "selected" && c.library.books.includes(id)) {
      const books = c.library.books.filter((b) => b !== id);
      setContext(key, {
        library: books.length ? { mode: "selected", books } : { mode: "off" },
        attachment: c.attachment?.bookId === id ? undefined : c.attachment,
      });
    } else if (c.attachment?.bookId === id)
      setContext(key, { library: c.library });
  }
}
