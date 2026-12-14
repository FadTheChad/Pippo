<script setup lang="ts">
import { useElementSize } from "@vueuse/core";
import {
  computed,
  onScopeDispose,
  ref,
  toRefs,
  useTemplateRef,
  watch,
} from "vue";
import {
  type BookDetailDto,
  commands,
  type NoteDto,
  type NoteSummary,
} from "../../bindings";
import { useDefaultModel } from "../../composables/useChatModel";
import { useLibrary } from "../../composables/useLibrary";
import { type NoteJob, useNoteJobs } from "../../composables/useNoteJobs";
import { useStudyNavigation } from "../../composables/useStudyNavigation";
import {
  forgetNoteContext,
  readerState,
} from "../../composables/useStudyState";
import { noteRequestSectionIds } from "../../lib/notes";
import { notifyError } from "../../lib/notify";
import { errorText } from "../../transport";
import BookNavigation from "./book/BookNavigation.vue";
import BookNoteView from "./book/BookNoteView.vue";
import BookReader from "./book/BookReader.vue";
import NoteComposer from "./book/NoteComposer.vue";

const props = defineProps<{ bookId: string }>();

const detail = ref<BookDetailDto | null>(null);
const notes = ref<NoteSummary[]>([]);
const storedNote = ref<NoteDto | null>(null);
const noteError = ref("");
const retry = ref(0);
const frame = useTemplateRef<HTMLElement>("frame");
const { width } = useElementSize(frame);
const compact = computed(() => width.value > 0 && width.value < 620);
const medium = computed(() => width.value >= 620 && width.value < 800);
const railButton = useTemplateRef<{ $el: HTMLElement }>("railButton");
const railOpen = ref(false);
const railCollapsed = ref(false);
const workspace = readerState(props.bookId);
const {
  sectionId: activeSectionId,
  navigation: navigationRequest,
  noteId: activeNoteId,
  selection,
  instructions,
} = toRefs(workspace);
watch(activeSectionId, (id) => {
  if (workspace.followSection && id)
    selection.value = { wholeBook: false, sectionIds: [id] };
});
const { ask } = useStudyNavigation();
const loaded = ref(false);
const loadError = ref("");
const { touch, books, refreshNoteCount } = useLibrary();
const { defaultModel } = useDefaultModel();
const noteJobs = useNoteJobs();
let loadAttempt = 0;

watch(activeNoteId, (id) => noteJobs.setViewed(id), { immediate: true });
onScopeDispose(() => noteJobs.setViewed(null));

const sections = computed(() => detail.value?.sections ?? []);
const activeSection = computed(
  () =>
    sections.value.find((section) => section.id === activeSectionId.value) ??
    null,
);
const activeJob = computed(() =>
  activeNoteId.value ? noteJobs.job(activeNoteId.value) : undefined,
);
watch(activeJob, (job, previous) => {
  if (
    !job &&
    previous &&
    activeNoteId.value === previous.id &&
    storedNote.value?.id !== previous.id
  )
    retry.value++;
});

function fromJob(job: NoteJob): NoteDto {
  return {
    id: job.id,
    bookId: job.bookId,
    title: job.title,
    content: job.content,
    sectionIds: [...job.sectionIds],
    // The persisted snapshot replaces the job before the editor is unlocked.
    status: "generating",
    error: job.error || null,
    model: job.model,
    createdAt: job.createdAt,
    updatedAt: job.updatedAt,
    resumable: false,
  };
}

const allNotes = computed(() => {
  const merged = new Map(notes.value.map((note) => [note.id, note]));
  for (const job of noteJobs.all.value) {
    if (job.bookId === props.bookId)
      merged.set(job.id, {
        id: job.id,
        bookId: job.bookId,
        title: job.title,
        status: job.status,
        updatedAt: job.updatedAt,
      });
  }
  return [...merged.values()].sort(
    (a, b) => (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
});

const activeNote = computed(() =>
  activeJob.value
    ? fromJob(activeJob.value)
    : storedNote.value?.id === activeNoteId.value
      ? storedNote.value
      : null,
);
watch(
  [activeNoteId, retry],
  async ([id], _, cleanup) => {
    let current = true;
    cleanup(() => {
      current = false;
    });
    storedNote.value = null;
    noteError.value = "";
    if (!id || noteJobs.job(id)) return;
    try {
      const result = await commands.getNote(id);
      if (!current) return;
      if (result.status === "error") {
        if (result.error.kind === "notFound") {
          activeNoteId.value = null;
          return;
        }
        throw result.error;
      }
      storedNote.value = result.data;
    } catch (e) {
      if (current) noteError.value = errorText(e);
    }
  },
  { immediate: true },
);
const generating = computed(() => activeNote.value?.status === "generating");
const canMake = computed(
  () =>
    loaded.value &&
    !!defaultModel.value?.model &&
    sections.value.length > 0 &&
    (selection.value.wholeBook || selection.value.sectionIds.length > 0) &&
    !noteJobs.all.value.some((job) => job.bookId === props.bookId),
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
    activeSectionId.value ??= result.data.sections[0]?.id ?? null;
    if (
      !selection.value.wholeBook &&
      !selection.value.sectionIds.length &&
      activeSectionId.value
    )
      selection.value = {
        wholeBook: false,
        sectionIds: [activeSectionId.value],
      };
    loaded.value = true;
    void touch(bookId);
    void loadNotes();
    const running = noteJobs.active.value.find((job) => job.bookId === bookId);
    if (running && !activeNoteId.value) activeNoteId.value = running.id;
  } catch (error) {
    if (current === loadAttempt) loadError.value = errorText(error);
  }
}

void load();

noteJobs.onFinished((note) => {
  if (note?.bookId !== props.bookId) return;
  if (activeNoteId.value === note.id) storedNote.value = note;
  notes.value = [
    {
      id: note.id,
      bookId: note.bookId,
      title: note.title,
      status: note.status,
      updatedAt: note.updatedAt ?? Date.now(),
    },
    ...notes.value.filter((n) => n.id !== note.id),
  ];
});

function readSection(sectionId: string) {
  workspace.page =
    sections.value.find((s) => s.id === sectionId)?.startPage ?? 1;
  railOpen.value = false;
  activeSectionId.value = sectionId;
  navigationRequest.value++;
  activeNoteId.value = null;
}
function pageChanged(page: number) {
  const found = sections.value.findLast(
    (s) =>
      s.startPage !== null &&
      s.endPage !== null &&
      s.startPage <= page &&
      page <= s.endPage,
  );
  if (found) activeSectionId.value = found.id;
}

function openNote(noteId: string) {
  railOpen.value = false;
  activeNoteId.value = noteId;
}

function makeNotes() {
  if (!canMake.value) return;
  const noteId = noteJobs.start(
    props.bookId,
    noteRequestSectionIds(selection.value),
    instructions.value,
  );
  if (!noteId) return;
  activeNoteId.value = noteId;
  instructions.value = "";
}

function stopNotes() {
  if (activeNoteId.value) noteJobs.stop(activeNoteId.value);
}

const makeLabel = computed(() =>
  selection.value.wholeBook
    ? "Make notes for whole book"
    : selection.value.sectionIds.length === 1
      ? `Make notes for ${sections.value.find((s) => s.id === selection.value.sectionIds[0])?.title ?? "section"}`
      : `Make notes for ${selection.value.sectionIds.length} sections`,
);
function askSource() {
  const source = activeNote.value ?? activeSection.value;
  if (source)
    void ask(props.bookId, source.title, {
      kind: activeNote.value ? "note" : "section",
      id: source.id,
    });
}
function resume() {
  const note = activeNote.value;
  if (note?.resumable)
    noteJobs.start(props.bookId, note.sectionIds, undefined, note);
}

function onSaved(id: string, title: string, content: string) {
  const note = notes.value.find((item) => item.id === id);
  if (note) {
    note.title = title;
    note.updatedAt = Date.now();
    note.status = "done";
    if (storedNote.value?.id === id)
      Object.assign(storedNote.value, {
        title,
        content,
        status: "done",
        error: null,
        resumable: false,
        updatedAt: note.updatedAt,
      });
  }
}

function onDeleted(id: string) {
  void refreshNoteCount(props.bookId);
  forgetNoteContext(id);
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
            {{
              books.find(b=>b.id===bookId)?.title || detail?.book.title || "Book"
            }}
          </span>
        </template>
        <template #right>
          <UButton
            v-if="detail && (activeNote || activeSection)"
            color="neutral"
            variant="ghost"
            size="sm"
            :label="activeNote?'Ask about note':'Ask about section'"
            @click="askSource"
          />
          <UButton
            v-if="compact || medium"
            ref="railButton"
            icon="i-lucide-list-tree"
            color="neutral"
            variant="ghost"
            aria-label="Book navigation"
            aria-controls="book-navigation"
            :aria-expanded="compact?railOpen:!railCollapsed"
            @click="compact ? railOpen=!railOpen : railCollapsed=!railCollapsed"
          />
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

      <div
        v-else-if="detail"
        ref="frame"
        class="book-workspace relative flex h-full min-h-0"
      >
        <aside
          v-if="!compact"
          v-show="!medium || !railCollapsed"
          id="book-navigation"
          class="book-rail flex w-64 shrink-0 flex-col border-r border-default bg-muted"
        >
          <BookNavigation
            v-model:selection="selection"
            @update:selection="workspace.followSection=false"
            :sections="sections"
            :notes="allNotes"
            :active-section-id="activeSectionId"
            :active-note-id="activeNoteId"
            @read="readSection"
            @note="openNote"
          />
        </aside>
        <USlideover
          v-else
          v-model:open="railOpen"
          title="Book navigation"
          side="left"
          :ui="{content:'top-(--titlebar-height) w-72',body:'min-h-0 overflow-hidden p-0 sm:p-0',overlay:'top-(--titlebar-height)'}"
          @after:leave="railButton?.$el.focus()"
          ><template #body
            ><BookNavigation
              id="book-navigation"
              v-model:selection="selection"
              @update:selection="workspace.followSection=false"
              :sections="sections"
              :notes="allNotes"
              :active-section-id="activeSectionId"
              :active-note-id="activeNoteId"
              @read="readSection"
              @note="openNote"
            /></template
          ></USlideover
        >

        <section class="flex min-w-0 flex-1 flex-col">
          <div class="min-h-0 flex-1">
            <UAlert
              v-if="activeNoteId && noteError"
              title="Could not open note"
              :description="noteError"
              :actions="[{label:'Retry',onClick:()=>retry++},{label:'Back to source',onClick:()=>activeNoteId=null}]"
            />
            <BookNoteView
              v-else-if="activeNote"
              :note="activeNote"
              :continuable="activeNote.resumable && !noteJobs.all.value.some(j=>j.bookId===bookId)"
              @resume="resume"
              @source="activeNoteId=null"
              :progress="activeJob?.progress"
              :phase="activeJob?.phase"
              :reasoning="activeJob?.reasoning"
              @saved="onSaved"
              @deleted="onDeleted"
            />
            <USkeleton v-else-if="activeNoteId" class="mx-4 mt-6 h-6 w-1/2" />
            <BookReader
              v-else
              :book-id="props.bookId"
              :pdf-path="detail.pdfPath"
              :section="activeSection"
              :navigation-request="navigationRequest"
              @page="pageChanged"
            />
          </div>
          <!-- Matches the surface above so the prompt rests on it, not on a bar. -->
          <div
            class="book-composer shrink-0 px-4 pt-2 pb-5 sm:px-6"
            :class="activeNote ? 'bg-default' : 'bg-muted'"
          >
            <NoteComposer
              v-model:instructions="instructions"
              :disabled="!canMake"
              :generating="generating"
              :stopping="activeJob?.stopping"
              :label="makeLabel"
              @make="makeNotes"
              @stop="stopNotes"
            />
          </div>
        </section>
      </div>
    </template>
  </UDashboardPanel>
</template>

<style scoped>
.book-workspace {
  container-type: inline-size;
}
@container (min-width: 620px) and (max-width: 800px) {
  .book-rail {
    width: 12rem;
  }
}
@media (max-height: 600px) {
  .book-workspace :deep(.note-head) {
    padding-top: 0.5rem;
  }
  .book-workspace :deep(.book-composer) {
    padding-bottom: 0.5rem;
  }
}
</style>
