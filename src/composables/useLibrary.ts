import { open } from "@tauri-apps/plugin-dialog";
import { computed, reactive, ref } from "vue";
import { type BookDto_Serialize as BookDto, commands } from "../bindings";
import { notify, notifyError } from "../lib/notify";
import { errorText } from "../transport";
import { discardBookDrafts } from "./useNoteDraft";
import { useNoteJobs } from "./useNoteJobs";
import { useShell } from "./useShell";
import { forgetBookContext } from "./useStudyState";
import { useTabs } from "./useTabs";

export type { BookDto };

export type ImportingBook = {
  id: number;
  path: string;
  fileName: string;
  status: "Queued" | "Importing" | "Failed";
  error?: string;
};

const books = ref<BookDto[]>([]);
const importRows = ref<ImportingBook[]>([]);
// A failed row is actionable on the shelf, not work still running in the background.
const importing = computed(() =>
  importRows.value.filter((job) => job.status !== "Failed"),
);
const rowKeys = new Map<string, number>();
const loaded = ref(false);
const loading = ref(false);
const loadError = ref(false);

const deleteTarget = ref<BookDto | null>(null);
const deleteOpen = ref(false);
const renameTarget = ref<BookDto | null>(null);
const renameOpen = ref(false);
const renameTitle = ref("");
const renaming = ref(false);

let importId = 0;

function sortBooks() {
  books.value = [...books.value].sort(
    (a, b) => (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
}

function upsert(book: BookDto) {
  const at = books.value.findIndex((b) => b.id === book.id);
  if (at < 0) books.value.push(book);
  else books.value[at] = book;
  sortBooks();
}

async function refreshNoteCount(id: string) {
  const book = books.value.find((b) => b.id === id);
  if (!book) return;
  try {
    const r = await commands.bookNoteCount(id);
    if (r.status === "error") throw r.error;
    const current = books.value.find((b) => b.id === id);
    if (current) current.noteCount = r.data;
  } catch (e) {
    notifyError("Could not refresh note count", e);
  }
}

async function load() {
  loading.value = true;
  loadError.value = false;
  try {
    const result = await commands.listBooks();
    if (result.status === "error") throw result.error;
    books.value = result.data;
    sortBooks();
    loaded.value = true;
    return true;
  } catch (error) {
    loadError.value = true;
    notifyError("Could not load library", error);
    return false;
  } finally {
    loading.value = false;
  }
}

function fileName(path: string) {
  return path.split(/[\\/]/).pop() || path;
}

function dropRow(id: number) {
  const index = importRows.value.findIndex((item) => item.id === id);
  if (index >= 0) importRows.value.splice(index, 1);
}

async function importOne(job: ImportingBook) {
  job.status = "Importing";
  job.error = undefined;
  try {
    const result = await commands.importBook(job.path);
    if (result.status === "error") throw result.error;
    rowKeys.set(result.data.id, job.id);
    upsert(result.data);
    dropRow(job.id);
    return result.data;
  } catch (error) {
    job.status = "Failed";
    job.error = errorText(error);
  }
}

async function importPaths(paths: string[]) {
  const jobs = paths.filter(Boolean).map((path) =>
    reactive<ImportingBook>({
      id: ++importId,
      path,
      fileName: fileName(path),
      status: "Queued",
    }),
  );
  importRows.value.unshift(...jobs);
  const imported: BookDto[] = [];
  for (const job of jobs) {
    const book = await importOne(job);
    if (book) imported.push(book);
  }
  // Imports can also start from chat, outside the shelf.
  const failed = jobs.length - imported.length;
  if (jobs.length > 1) {
    notify({
      title: `Imported ${imported.length} of ${jobs.length} PDFs`,
      description: failed ? "Retry failed imports in Library." : undefined,
      color: failed ? "warning" : "success",
    });
  } else if (failed)
    notifyError(`Could not import ${jobs[0].fileName}`, jobs[0].error);
  return imported;
}

function retryImport(id: number) {
  const job = importRows.value.find((item) => item.id === id);
  if (job?.status === "Failed") return importOne(job);
}

function removeImport(id: number) {
  if (
    importRows.value.some((item) => item.id === id && item.status === "Failed")
  )
    dropRow(id);
}

async function pickAndImport() {
  try {
    const selected = await open({
      multiple: true,
      directory: false,
      filters: [{ name: "PDF books", extensions: ["pdf"] }],
    });
    if (!selected) return [];
    return await importPaths(Array.isArray(selected) ? selected : [selected]);
  } catch (error) {
    notifyError("Could not open the PDF picker", error);
    return [];
  }
}

async function rename(id: string, title: string) {
  const nextTitle = title.trim();
  if (!nextTitle) return false;
  try {
    const result = await commands.renameBook(id, nextTitle);
    if (result.status === "error") throw result.error;
    const book = books.value.find((b) => b.id === id);
    if (book) book.title = result.data;
    if (renameTarget.value?.id === id) renameTarget.value.title = result.data;
    return true;
  } catch (error) {
    notifyError("Could not rename book", error);
    return false;
  }
}

async function remove(id: string) {
  try {
    const result = await commands.deleteBook(id);
    if (result.status === "error") throw result.error;
    // Navigate first so the book page never races its own deletion.
    useNoteJobs().discardBook(id);
    discardBookDrafts(id);
    forgetBookContext(id);
    rowKeys.delete(id);
    await useTabs().closeBook(id);
    books.value = books.value.filter((book) => book.id !== id);
    return true;
  } catch (error) {
    notifyError("Could not delete book", error);
    return false;
  }
}

/** Bumps "recent" when a book is opened, without navigating. */
async function touch(id: string) {
  try {
    const result = await commands.touchBook(id);
    if (result.status === "error") throw result.error;
    const book = books.value.find((b) => b.id === id);
    if (book) {
      book.updatedAt = Date.now();
      sortBooks();
    }
  } catch (error) {
    notifyError("Could not update recent books", error);
  }
}

async function openBook(
  id: string,
  opts: { newTab?: boolean; replace?: boolean } = {},
) {
  useShell().sidebarOpen.value = false;
  await useTabs().openBook(id, opts);
}

function askDelete(book: BookDto) {
  deleteTarget.value = book;
  deleteOpen.value = true;
}

async function confirmDelete() {
  const book = deleteTarget.value;
  deleteOpen.value = false;
  if (book) await remove(book.id);
}

function askRename(book: BookDto) {
  renameTarget.value = book;
  renameTitle.value = book.title;
  renameOpen.value = true;
}

async function confirmRename() {
  const book = renameTarget.value;
  if (!book || renaming.value || !renameTitle.value.trim()) return;
  renaming.value = true;
  const renamed = await rename(book.id, renameTitle.value);
  renaming.value = false;
  if (renamed) renameOpen.value = false;
}

export function useLibrary() {
  return {
    books,
    refreshNoteCount,
    importing,
    importRows,
    rowKey: (id: string) => rowKeys.get(id) ?? id,
    loaded,
    loading,
    loadError,
    load,
    import: importPaths,
    pickAndImport,
    retryImport,
    removeImport,
    touch,
    rename,
    remove,
    openBook,
    deleteTarget,
    deleteOpen,
    askDelete,
    confirmDelete,
    renameTarget,
    renameOpen,
    renameTitle,
    renaming,
    askRename,
    confirmRename,
  };
}
