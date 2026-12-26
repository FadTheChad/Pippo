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
import { type BookDetailDto, commands } from "../../bindings";
import { useBookNotes } from "../../composables/useBookNotes";
import { useDefaultModel } from "../../composables/useChatModel";
import { useLibrary } from "../../composables/useLibrary";
import { provisionalId } from "../../composables/useNoteDraft";
import { useNoteJobs } from "../../composables/useNoteJobs";
import { useProviders } from "../../composables/useProviders";
import { useShell } from "../../composables/useShell";
import { useStudyNavigation } from "../../composables/useStudyNavigation";
import { readerState } from "../../composables/useStudyState";
import { generationScope, noteRequestSectionIds } from "../../lib/notes";
import { errorText } from "../../transport";
import BookNavigation from "./book/BookNavigation.vue";
import BookNoteView from "./book/BookNoteView.vue";
import BookReader from "./book/BookReader.vue";
import NoteComposer from "./book/NoteComposer.vue";

const props = defineProps<{ bookId: string }>();

const detail = ref<BookDetailDto | null>(null);
const frame = useTemplateRef<HTMLElement>("frame");
const { width } = useElementSize(frame);
const compact = computed(() => width.value > 0 && width.value < 620);
const overlayRail = computed(
  () => focused.value || compact.value || (split.value && width.value < 1050),
);
const railButton = useTemplateRef<{ $el: HTMLElement }>("railButton");
const railOpen = ref(false);
const noteView = useTemplateRef<InstanceType<typeof BookNoteView>>("noteView");
const workspace = readerState(props.bookId);
const { railCollapsed, split: wantsSplit } = toRefs(workspace);
let openingEditor = false;
function restoreFocus(event: Event) {
  event.preventDefault();
  if (openingEditor || editing.value) noteView.value?.focusEditor();
  else railButton.value?.$el.focus();
  openingEditor = false;
}
const { providers, loaded: providersLoaded } = useProviders();
const { sidebarCollapsed } = useShell();
const focused = ref(false);
let restoreSidebar = false;
function setFocus(enabled: boolean) {
  focused.value = enabled;
  railOpen.value = false;
  if (enabled) {
    restoreSidebar = !sidebarCollapsed.value;
    sidebarCollapsed.value = true;
  } else if (restoreSidebar) {
    sidebarCollapsed.value = false;
    restoreSidebar = false;
  }
}
watch(sidebarCollapsed, (collapsed) => {
  if (!collapsed && focused.value) setFocus(false);
});
onScopeDispose(() => {
  if (restoreSidebar) sidebarCollapsed.value = false;
});
const canSplit = computed(() => width.value >= 780);
const split = computed(
  () => wantsSplit.value && canSplit.value && !!activeNoteId.value,
);
const panels = [
  { slot: "source" as const, defaultSize: 50, minSize: 40 },
  { slot: "notes" as const, defaultSize: 50, minSize: 40 },
];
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
const {
  activeNote,
  activeJob,
  allNotes,
  editing,
  editRequest,
  noteError,
  notesError,
  notesLoading,
  loadNotes,
  loadActive,
  selectNote,
  createNote,
  onDeleted,
  noteActions,
} = useBookNotes(props.bookId, activeNoteId);
const { ask } = useStudyNavigation();
const loaded = ref(false);
const loadError = ref("");
const { touch, books } = useLibrary();
const { defaultModel } = useDefaultModel();
const noteJobs = useNoteJobs();
let loadAttempt = 0;

const readerMounted = ref(!activeNoteId.value);
watch([activeNoteId, split], ([id, enabled]) => {
  if (id) railOpen.value = false;
  if (!id || enabled) readerMounted.value = true;
});

const sections = computed(() => detail.value?.sections ?? []);
const title = computed(
  () =>
    books.value.find((b) => b.id === props.bookId)?.title ||
    detail.value?.book.title ||
    "Book",
);
const scope = computed(() => generationScope(sections.value, selection.value));
const jobScope = computed(() => {
  const ids = activeJob.value?.sectionIds;
  return ids
    ? generationScope(sections.value, {
        wholeBook: !ids.length,
        sectionIds: ids,
      }).summary
    : undefined;
});
const activeSection = computed(
  () =>
    sections.value.find((section) => section.id === activeSectionId.value) ??
    null,
);
const generating = computed(() => activeJob.value?.status === "generating");
const missingProvider = computed(
  () =>
    activeNote.value?.resumable &&
    providersLoaded.value &&
    !providers.value.some((p) => p.id === activeNote.value?.model?.providerId),
);
const canAsk = computed(() =>
  activeNoteId.value
    ? !!noteActions.askable(activeNoteId.value)
    : !!activeSection.value,
);
const canMake = computed(
  () =>
    loaded.value &&
    !!defaultModel.value?.model &&
    scope.value.units.length > 0 &&
    (selection.value.wholeBook ||
      selection.value.sectionIds.every((id) => scope.value.included.has(id))) &&
    !noteJobs.all.value.some((job) => job.bookId === props.bookId),
);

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
      workspace.followSection &&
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
    if (running && !activeNoteId.value && workspace.page === null)
      activeNoteId.value = running.id;
  } catch (error) {
    if (current === loadAttempt) loadError.value = errorText(error);
  }
}

void load();

function follow() {
  if (!activeSectionId.value) return;
  workspace.followSection = !workspace.followSection;
  if (workspace.followSection)
    selection.value = { wholeBook: false, sectionIds: [activeSectionId.value] };
}

function editNote(id: string) {
  if (id === provisionalId(props.bookId)) return newNote();
  openingEditor = railOpen.value;
  railOpen.value = false;
  selectNote(id, true);
}
function newNote() {
  if (activeNoteId.value !== provisionalId(props.bookId))
    workspace.beforeDraft = activeNoteId.value;
  openingEditor = railOpen.value;
  railOpen.value = false;
  createNote();
  if (!openingEditor && editing.value) noteView.value?.focusEditor();
}
function cancelNewNote() {
  const previous = workspace.beforeDraft;
  workspace.beforeDraft = null;
  if (previous && allNotes.value.some((note) => note.id === previous))
    selectNote(previous);
  else activeNoteId.value = null;
}
function readSection(sectionId: string) {
  workspace.page =
    sections.value.find((s) => s.id === sectionId)?.startPage ?? 1;
  railOpen.value = false;
  activeSectionId.value = sectionId;
  navigationRequest.value++;
  if (!split.value) activeNoteId.value = null;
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
  if (noteId === provisionalId(props.bookId)) return newNote();
  railOpen.value = false;
  selectNote(noteId);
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
}

function stopNotes() {
  if (activeNoteId.value) noteJobs.stop(activeNoteId.value);
}

const makeLabel = computed(() => {
  const { units, summary } = scope.value;
  if (!units.length) return "Select sections for notes";
  if (selection.value.wholeBook)
    return `Make notes for whole book · ${summary}`;
  if (units.length === 1 && scope.value.included.size === 1) {
    const title = sections.value.find((s) => s.id === units[0].id)?.title;
    if (title) return `Make notes for ${title}`;
  }
  return `Make notes for ${summary}`;
});
function askSource() {
  if (!canAsk.value) return;
  if (activeNoteId.value) return noteActions.askNote(activeNoteId.value);
  const section = activeSection.value;
  if (section)
    void ask(props.bookId, section.title, { kind: "section", id: section.id });
}
function resume() {
  const note = activeNote.value;
  if (note?.resumable)
    noteJobs.start(props.bookId, note.sectionIds, undefined, note);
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
          <span
            :title="title"
            class="truncate py-1 text-sm font-medium text-highlighted"
            >{{
              title
            }}</span
          >
        </template>
        <template #right>
          <UButton
            v-if="detail"
            size="sm"
            variant="ghost"
            color="neutral"
            :aria-pressed="focused"
            aria-label="Reading focus"
            :title="focused ? 'Exit reading focus' : 'Reading focus'"
            :icon="focused ? 'i-lucide-minimize-2' : 'i-lucide-maximize-2'"
            @click="setFocus(!focused)"
          />
          <UButton
            v-if="activeNoteId && (canSplit || wantsSplit)"
            size="sm"
            variant="ghost"
            color="neutral"
            :aria-pressed="split"
            icon="i-lucide-columns-2"
            :label="split?'Note only':canSplit?'Split view':'Split paused'"
            :title="canSplit ? undefined : 'Split view resumes when there is room. Click to keep note only.'"
            @click="wantsSplit=!wantsSplit"
          />
          <UButton
            v-if="detail && canAsk"
            color="neutral"
            variant="ghost"
            size="sm"
            :label="compact ? 'Ask' : activeNote?'Ask about note':'Ask about section'"
            :title="activeNote?'Ask about note':'Ask about section'"
            @click="askSource"
          />
          <UButton
            v-if="detail"
            ref="railButton"
            icon="i-lucide-list-tree"
            color="neutral"
            variant="ghost"
            aria-label="Book navigation"
            aria-controls="book-navigation"
            :aria-expanded="overlayRail?railOpen:!railCollapsed"
            @click="overlayRail ? railOpen=!railOpen : railCollapsed=!railCollapsed"
          />
          <span
            v-if="!compact && detail?.book.pageCount != null"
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
          v-if="!overlayRail"
          v-show="!railCollapsed"
          id="book-navigation"
          class="book-rail flex w-64 shrink-0 flex-col border-r border-default bg-muted"
        >
          <BookNavigation
            v-model:selection="selection"
            :book-id="bookId"
            @update:selection="workspace.followSection=false"
            :sections="sections"
            :notes="allNotes"
            :notes-error="notesError"
            :notes-loading="notesLoading"
            @retry="loadNotes"
            :note-actions="noteActions"
            :following="workspace.followSection"
            :active-section-id="activeSectionId"
            :active-note-id="activeNoteId"
            @read="readSection"
            @note="openNote"
            @edit="editNote"
            @create="newNote"
            @follow="follow"
          />
        </aside>
        <USlideover
          v-else
          v-model:open="railOpen"
          title="Book navigation"
          side="left"
          :ui="{content:'top-(--titlebar-height) w-72',body:'min-h-0 overflow-hidden p-0 sm:p-0',overlay:'top-(--titlebar-height)'}"
          :content="{ onCloseAutoFocus: restoreFocus }"
          ><template #body
            ><BookNavigation
              id="book-navigation"
              v-model:selection="selection"
              :book-id="bookId"
              @update:selection="workspace.followSection=false"
              :sections="sections"
              :notes="allNotes"
              :notes-error="notesError"
              :notes-loading="notesLoading"
              @retry="loadNotes"
              :note-actions="noteActions"
              :following="workspace.followSection"
              :active-section-id="activeSectionId"
              :active-note-id="activeNoteId"
              @read="readSection"
              @note="openNote"
              @edit="editNote"
              @create="newNote"
              @follow="follow"
            /></template
          ></USlideover
        >

        <section class="flex min-w-0 flex-1 flex-col">
          <USplitter
            id="study"
            auto-save-id="pippo-study"
            :items="panels"
            :disabled="!split"
            class="study-panes relative min-h-0 flex-1"
            :data-mode="split?'split':activeNoteId?'write':'read'"
          >
            <template #source>
              <BookReader
                v-if="readerMounted"
                :inert="!!activeNoteId && !split"
                :book-id="props.bookId"
                :pdf-path="detail.pdfPath"
                :section="activeSection"
                :navigation-request="navigationRequest"
                @page="pageChanged"
              />
            </template>
            <template #notes>
              <div class="flex h-full min-h-0 w-full min-w-0 flex-col">
                <UAlert
                  v-if="missingProvider"
                  title="Original provider unavailable"
                  description="To continue, use the original connection or start new notes from the source."
                  variant="subtle"
                  color="warning"
                />
                <UAlert
                  v-if="activeNoteId && noteError"
                  title="Could not open note"
                  :description="noteError"
                  :actions="[{label:'Retry',onClick:loadActive},{label:'Back to source',onClick:()=>activeNoteId=null}]"
                />
                <BookNoteView
                  v-else-if="activeNote"
                  ref="noteView"
                  :scope-label="jobScope"
                  class="min-h-0 flex-1"
                  :note="activeNote"
                  :start-editing="editRequest===activeNote.id"
                  :pdf-export="detail.pdfExport"
                  @editing="editing=$event; if($event) editRequest=null"
                  :continuable="activeNote.resumable && !missingProvider && !noteJobs.all.value.some(j=>j.bookId===bookId)"
                  @resume="resume"
                  @retry="noteJobs.retryLoad"
                  @dismiss="noteJobs.dismiss"
                  @source="activeNoteId=null"
                  @cancel-draft="cancelNewNote"
                  :job="activeJob"
                  @deleted="onDeleted"
                />
                <USkeleton
                  v-else-if="activeNoteId"
                  class="mx-4 mt-6 h-6 w-1/2"
                />
              </div>
            </template>
          </USplitter>
          <div
            v-if="!activeNoteId || generating"
            class="shrink-0 border-t border-default bg-default px-3 py-1"
          >
            <NoteComposer
              v-model:instructions="instructions"
              :disabled="!canMake"
              :generating="generating"
              :stopping="activeJob?.stopping"
              :label="makeLabel"
              :scope-label="scope.summary"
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
.study-panes:not([data-mode="split"]) > :deep([data-slot="handle"]),
.study-panes[data-mode="read"] > :deep([data-slot="panel"]:last-child) {
  display: none;
}
.study-panes[data-mode="write"] > :deep([data-slot="panel"]:first-child) {
  position: absolute;
  inset: 0;
  /* EmbedPDF sets visibility on descendants inside its shadow root. Hide the
     composite layer without changing the stage dimensions or detaching it. */
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
}
.study-panes > :deep([data-slot="panel"]) {
  min-width: 0;
  min-height: 0;
}
.book-workspace {
  container-type: inline-size;
}
@container (min-width: 620px) and (max-width: 800px) {
  .book-rail {
    width: 12rem;
  }
}
</style>
