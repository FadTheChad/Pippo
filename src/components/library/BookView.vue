<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { type BookDetailDto, commands, type NoteDto } from "../../bindings";
import { useLibrary } from "../../composables/useLibrary";
import { type NoteJob, useNoteJobs } from "../../composables/useNoteJobs";
import { type NoteSelection, noteRequestSectionIds } from "../../lib/notes";
import { notifyError } from "../../lib/notify";
import { errorText } from "../../transport";
import BookNotesList from "./book/BookNotesList.vue";
import BookNoteView from "./book/BookNoteView.vue";
import BookReader from "./book/BookReader.vue";
import BookSectionTree from "./book/BookSectionTree.vue";
import NoteComposer from "./book/NoteComposer.vue";

const props = defineProps<{ bookId: string }>();

const detail = ref<BookDetailDto | null>(null);
const notes = ref<NoteDto[]>([]);
const loaded = ref(false);
const loadError = ref("");
const activeSectionId = ref<string | null>(null);
const navigationRequest = ref(0);
const activeNoteId = ref<string | null>(null);
const selection = ref<NoteSelection>({
  wholeBook: true,
  sectionIds: [],
});
const instructions = ref("");
const { touch } = useLibrary();
const noteJobs = useNoteJobs();
let loadAttempt = 0;
let noteAttempt = 0;

const sections = computed(() => detail.value?.sections ?? []);
const activeSection = computed(
  () =>
    sections.value.find((section) => section.id === activeSectionId.value) ??
    null,
);
const activeJob = computed(() =>
  activeNoteId.value ? noteJobs.job(activeNoteId.value) : undefined,
);

function fromJob(job: NoteJob): NoteDto {
  return {
    id: job.id,
    bookId: job.bookId,
    title: job.title,
    content: job.content,
    sectionIds: [...job.sectionIds],
    status: job.status,
    model: job.model,
    createdAt: job.createdAt,
    updatedAt: job.updatedAt,
  };
}

const allNotes = computed(() => {
  const merged = new Map(notes.value.map((note) => [note.id, note]));
  for (const job of noteJobs.all.value) {
    if (job.bookId === props.bookId) merged.set(job.id, fromJob(job));
  }
  return [...merged.values()].sort(
    (a, b) => (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
});

const activeNote = computed(
  () => allNotes.value.find((note) => note.id === activeNoteId.value) ?? null,
);
const generating = computed(() => activeNote.value?.status === "generating");
const canMake = computed(
  () =>
    loaded.value &&
    sections.value.length > 0 &&
    (selection.value.wholeBook || selection.value.sectionIds.length > 0) &&
    !generating.value,
);

async function loadNotes() {
  const bookId = props.bookId;
  const result = await commands.listNotes(bookId);
  if (result.status === "error") {
    notifyError("Could not load notes", result.error);
    return;
  }
  if (bookId === props.bookId) notes.value = result.data;
}

async function load() {
  const bookId = props.bookId;
  const current = ++loadAttempt;
  loaded.value = false;
  loadError.value = "";
  try {
    const result = await commands.getBook(bookId);
    if (result.status === "error") throw result.error;
    if (current !== loadAttempt) return;
    detail.value = result.data;
    activeSectionId.value = result.data.sections[0]?.id ?? null;
    loaded.value = true;
    void touch(bookId);
    void loadNotes();
    const running = noteJobs.active.value.find((job) => job.bookId === bookId);
    if (running) activeNoteId.value = running.id;
  } catch (error) {
    if (current === loadAttempt) loadError.value = errorText(error);
  }
}

watch(
  () => props.bookId,
  () => {
    detail.value = null;
    notes.value = [];
    activeNoteId.value = null;
    activeSectionId.value = null;
    selection.value = { wholeBook: true, sectionIds: [] };
    instructions.value = "";
    void load();
  },
  { immediate: true },
);

watch(
  () =>
    noteJobs.all.value
      .filter((job) => job.bookId === props.bookId)
      .map((job) => `${job.id}:${job.status}`)
      .join("|"),
  (next, previous) => {
    if (!previous) return;
    const before = new Map(
      previous.split("|").map((entry) => entry.split(":") as [string, string]),
    );
    const finished = next.split("|").some((entry) => {
      const [id, status] = entry.split(":");
      return before.get(id) === "generating" && status !== "generating";
    });
    if (finished) void loadNotes();
  },
);

function readSection(sectionId: string) {
  noteAttempt++;
  activeSectionId.value = sectionId;
  navigationRequest.value++;
  activeNoteId.value = null;
}

async function openNote(noteId: string) {
  activeNoteId.value = noteId;
  if (noteJobs.job(noteId)?.status === "generating") return;
  const current = ++noteAttempt;
  const result = await commands.getNote(noteId);
  if (result.status === "error") {
    if (current === noteAttempt)
      notifyError("Could not open notes", result.error);
    return;
  }
  const index = notes.value.findIndex((note) => note.id === noteId);
  if (index >= 0) notes.value[index] = result.data;
  else notes.value.push(result.data);
}

function makeNotes() {
  if (!canMake.value) return;
  const noteId = noteJobs.start(
    props.bookId,
    noteRequestSectionIds(selection.value),
    instructions.value,
  );
  if (!noteId) return;
  noteAttempt++;
  activeNoteId.value = noteId;
  instructions.value = "";
}

function stopNotes() {
  if (activeNoteId.value) noteJobs.stop(activeNoteId.value);
}

function onSaved(id: string, title: string, content: string) {
  noteJobs.forget(id);
  const note = notes.value.find((item) => item.id === id);
  if (note) {
    note.title = title;
    note.content = content;
    note.updatedAt = Date.now();
  } else if (activeNote.value) {
    notes.value.push({ ...activeNote.value, title, content });
  }
}

function onDeleted(id: string) {
  noteJobs.forget(id);
  notes.value = notes.value.filter((note) => note.id !== id);
  if (activeNoteId.value === id) activeNoteId.value = null;
}
</script>

<template>
  <UDashboardPanel
    id="book"
    :ui="{
      root: 'h-full min-h-0 overflow-hidden',
      body: 'min-h-0 gap-0 overflow-hidden p-0 sm:gap-0 sm:p-0',
    }"
  >
    <template #header>
      <UDashboardNavbar>
        <template #title>
          <span class="truncate py-1 text-sm font-medium text-highlighted">
            {{ detail?.book.title || "Book" }}
          </span>
        </template>
        <template #right>
          <span
            v-if="detail?.book.pageCount != null"
            class="shrink-0 text-xs text-dimmed"
          >
            {{ detail.book.pageCount }}
            {{ detail.book.pageCount === 1 ? "page" : "pages" }}
          </span>
        </template>
      </UDashboardNavbar>
    </template>

    <template #body>
      <div v-if="loadError" class="flex h-full items-center justify-center p-6">
        <UAlert
          class="w-full max-w-lg"
          title="Could not open this book"
          :description="loadError"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          :actions="[{ label: 'Try again', onClick: load }]"
        />
      </div>
      <div v-else-if="!loaded" class="flex flex-col gap-4 p-8" role="status">
        <span class="sr-only">Loading book…</span>
        <USkeleton class="h-5 w-1/3" />
        <USkeleton class="h-4 w-2/3" />
        <USkeleton class="h-4 w-1/2" />
      </div>

      <div v-else-if="detail" class="flex h-full min-h-0">
        <aside
          class="flex w-72 max-w-[42vw] shrink-0 flex-col border-r border-default bg-muted/25"
        >
          <BookSectionTree
            v-model:selection="selection"
            :sections="sections"
            :active-section-id="activeNoteId ? null : activeSectionId"
            @read="readSection"
          />
          <BookNotesList
            :notes="allNotes"
            :active-note-id="activeNoteId"
            @open="openNote"
          />
        </aside>

        <section class="flex min-w-0 flex-1 flex-col">
          <div class="min-h-0 flex-1">
            <BookNoteView
              v-if="activeNote"
              :note="activeNote"
              :progress="activeJob?.progress"
              :stream-error="activeJob?.error"
              @saved="onSaved"
              @deleted="onDeleted"
            />
            <BookReader
              v-else
              :book-id="props.bookId"
              :pdf-path="detail.pdfPath"
              :section="activeSection"
              :navigation-request="navigationRequest"
            />
          </div>
          <!-- Matches the surface above so the prompt rests on it, not on a bar. -->
          <div
            class="shrink-0 px-4 pt-2 pb-5 sm:px-6"
            :class="activeNote ? 'bg-default' : 'bg-muted'"
          >
            <NoteComposer
              v-model:instructions="instructions"
              :disabled="!canMake"
              :generating="generating"
              :progress="activeJob?.progress"
              @make="makeNotes"
              @stop="stopNotes"
            />
          </div>
        </section>
      </div>
    </template>
  </UDashboardPanel>
</template>
