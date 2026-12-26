<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  nextTick,
  onScopeDispose,
  ref,
  useTemplateRef,
  watch,
} from "vue";
import { commands, type NoteDto } from "../../../bindings";
import { useNoteDraft } from "../../../composables/useNoteDraft";
import type { NoteJob } from "../../../composables/useNoteJobs";
import { exported } from "../../../lib/export";
import { noteProgressText } from "../../../lib/notes";
import { notifyError } from "../../../lib/notify";
import AppMarkdown from "../../AppMarkdown.vue";
import DeleteConfirmModal from "../../DeleteConfirmModal.vue";
import NoteEditor from "./NoteEditor.vue";

const NotePdfModal = defineAsyncComponent(() => import("./NotePdfModal.vue"));

const props = defineProps<{
  note: NoteDto;
  job?: NoteJob;
  continuable?: boolean;
  startEditing?: boolean;
  scopeLabel?: string;
  pdfExport?: boolean;
}>();
const emit = defineEmits<{
  deleted: [id: string];
  resume: [];
  editing: [editing: boolean];
  source: [];
  cancelDraft: [];
  retry: [id: string];
  dismiss: [id: string];
}>();

const {
  editing,
  title: editTitle,
  content: editContent,
  start: startEdit,
  discard,
  dirty,
  saving,
  save,
  saveError,
  storageWarning,
  provisional,
} = useNoteDraft(() => props.note);
const editor = useTemplateRef<InstanceType<typeof NoteEditor>>("editor");
const body = useTemplateRef<HTMLElement>("body");
function focusEditor() {
  editor.value?.focus();
}
defineExpose({ focusEditor });
let readingPosition = 0;
watch(editing, (active) => {
  if (active) readingPosition = body.value?.scrollTop ?? 0;
  else
    void nextTick(() => {
      if (body.value) {
        body.value.scrollTop = readingPosition;
        body.value.focus({ preventScroll: true });
      }
    });
});
function cancelEdit() {
  discard();
  if (provisional.value) emit("cancelDraft");
}
const exporting = ref(false);
const discardOpen = ref(false);
const pdfOpen = ref(false);
const deleteOpen = ref(false);
const deleting = ref(false);
const copied = ref(false);
let copyTimer: ReturnType<typeof setTimeout> | undefined;

const generating = computed(() => props.note.status === "generating");
const progress = computed(() => props.job?.progress);
const phase = computed(() => props.job?.phase);
const progressText = computed(() => noteProgressText(progress.value));
const status = computed(() => {
  if (props.job?.unsaved) return "Not saved";
  if (generating.value) {
    if (props.job && props.job.status !== "generating") return "Saving…";
    return `${phase.value === "thinking" ? "Thinking" : "Writing notes"} · ${progressText.value}`;
  }
  if (props.note.status === "failed") return "Generation failed";
  if (props.note.status === "cancelled") return "Generation stopped";
  return "";
});

watch(
  [() => props.note.id, () => props.startEditing],
  () => {
    if (props.startEditing) startEdit();
  },
  { immediate: true },
);
watch([() => props.note.id, editing], () => emit("editing", editing.value), {
  immediate: true,
});

watch(
  () => props.note.id,
  () => {
    readingPosition = 0;
    pdfOpen.value = false;
    deleteOpen.value = false;
    discardOpen.value = false;
    copied.value = false;
    clearTimeout(copyTimer);
  },
);

function retryStored() {
  if (props.job?.unsaved) emit("retry", props.job.id);
}
function discardTemporary() {
  if (props.job?.unsaved) emit("dismiss", props.job.id);
}

async function copy() {
  const content = editing.value
    ? [editTitle.value, editContent.value].filter(Boolean).join("\n\n")
    : props.note.content;
  if (!content) return;
  try {
    await navigator.clipboard.writeText(content);
    copied.value = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copied.value = false;
    }, 1500);
  } catch (error) {
    notifyError("Could not copy notes", error);
  }
}

const exportItems = computed(() => [
  ...(props.pdfExport
    ? [
        {
          label: "PDF…",
          icon: "i-lucide-file-text",
          onSelect: () => {
            pdfOpen.value = true;
          },
        },
      ]
    : []),
  { label: "Markdown", icon: "i-lucide-file-code", onSelect: exportNote },
]);

async function exportNote() {
  if (exporting.value || generating.value) return;
  exporting.value = true;
  const { id } = props.note;
  try {
    const result = await commands.exportNoteToFile(id);
    if (result.status === "error") throw result.error;
    if (result.data) exported("Notes exported", result.data);
  } catch (error) {
    notifyError("Could not export notes", error);
  } finally {
    exporting.value = false;
  }
}

async function remove() {
  if (deleting.value) return;
  deleting.value = true;
  deleteOpen.value = false;
  try {
    const { id } = props.note;
    const result = await commands.deleteNote(id);
    if (result.status === "error") throw result.error;
    emit("deleted", id);
    discard(id);
  } catch (error) {
    notifyError("Could not delete notes", error);
  } finally {
    deleting.value = false;
  }
}

onScopeDispose(() => clearTimeout(copyTimer));
</script>

<template>
  <article class="flex h-full flex-col">
    <div class="shrink-0 px-4 pt-4 [@media(max-height:600px)]:pt-1">
      <header
        class="mx-auto w-full max-w-3xl border-b border-default pb-3 [@media(max-height:600px)]:pb-1.5"
      >
        <div
          class="mb-1 flex items-center justify-between gap-2 [@media(max-height:600px)]:mb-0"
        >
          <UButton
            color="neutral"
            variant="link"
            size="xs"
            icon="i-lucide-arrow-left"
            label="Back to source"
            class="px-0"
            @click="emit('source')"
          />
          <span v-if="editing" role="status" class="text-xs text-muted">
            {{
              saving ? 'Saving…' : dirty ? 'Unsaved changes' : provisional ? 'Draft' : 'Editing'
            }}
          </span>
        </div>
        <div v-if="editing" class="flex flex-wrap items-center gap-2">
          <UInput
            v-model="editTitle"
            aria-label="Note title"
            class="min-w-32 flex-1"
            :maxlength="200"
          />
          <UButton
            label="Cancel"
            color="neutral"
            variant="ghost"
            size="sm"
            :disabled="saving"
            @click="dirty ? discardOpen=true : cancelEdit()"
          />
          <UButton
            :label="saveError ? 'Retry save' : 'Save'"
            size="sm"
            :loading="saving"
            :disabled="!editTitle.trim()"
            @click="save"
          />
          <div
            v-if="storageWarning || saveError"
            role="alert"
            class="flex w-full items-center justify-between gap-2 text-xs"
          >
            <div class="min-w-0 [overflow-wrap:anywhere]">
              <p
                v-if="saveError"
                class="line-clamp-2 text-error"
                :title="saveError"
              >
                Could not save: {{ saveError }}
              </p>
              <p v-if="storageWarning" class="text-warning">
                These changes are only available in this window.
              </p>
            </div>
            <UButton
              :label="copied?'Copied':'Copy'"
              size="xs"
              color="neutral"
              variant="ghost"
              @click="copy"
            />
          </div>
          <UAlert
            v-if="note.resumable || continuable"
            class="w-full [@media(max-height:600px)]:p-2"
            :ui="{title:'text-xs'}"
            color="warning"
            variant="subtle"
            title="Saving these edits will prevent you from continuing note generation."
          />
        </div>
        <div v-else class="flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0 flex-1 basis-32">
            <h2
              :title="note.title"
              class="line-clamp-2 text-xl font-semibold tracking-tight [overflow-wrap:anywhere] text-highlighted [@media(max-height:600px)]:line-clamp-1 [@media(max-height:600px)]:text-base"
            >
              {{ note.title || "Untitled notes" }}
            </h2>
            <p
              v-if="status"
              class="mt-1 text-xs [@media(max-height:600px)]:mt-0"
              :class="note.status === 'failed' ? 'text-error' : 'text-dimmed'"
            >
              {{ status }}
            </p>
            <p v-if="generating && scopeLabel" class="mt-1 text-xs text-muted">
              {{ scopeLabel }}
            </p>
          </div>

          <div class="flex max-w-full flex-wrap items-center gap-0.5">
            <UButton
              v-if="continuable"
              size="xs"
              color="neutral"
              variant="outline"
              label="Continue notes"
              title="Continue from the last completed part. The unfinished part will be regenerated."
              @click="emit('resume')"
            />
            <UButton
              color="neutral"
              variant="ghost"
              size="xs"
              icon="i-lucide-pencil"
              label="Edit"
              :disabled="generating || !!job"
              @click="startEdit"
            />
            <UButton
              :icon="copied ? 'i-lucide-check' : 'i-lucide-copy'"
              color="neutral"
              variant="ghost"
              size="xs"
              aria-label="Copy notes"
              class="compact-action"
              :title="copied ? 'Copied' : 'Copy notes'"
              :disabled="!note.content"
              @click="copy"
            />
            <UDropdownMenu
              :items="exportItems"
              :disabled="generating || !!job || exporting"
              :content="{ align: 'end' }"
            >
              <UButton
                icon="i-lucide-download"
                color="neutral"
                variant="ghost"
                size="xs"
                aria-label="Export notes"
                class="compact-action"
                title="Export notes"
                :loading="exporting"
                :disabled="generating || !!job"
              />
            </UDropdownMenu>
            <UButton
              icon="i-lucide-trash-2"
              color="neutral"
              variant="ghost"
              size="xs"
              aria-label="Delete notes"
              class="compact-action"
              title="Delete notes"
              :disabled="generating || !!job"
              @click="deleteOpen = true"
            />
          </div>
        </div>

        <UProgress
          v-if="generating"
          :model-value="progress && progress.total>1 ? progress.index : null"
          :max="progress?.total || 100"
          size="2xs"
          class="mt-3 [@media(max-height:600px)]:mt-1"
          :get-value-text="() => progressText"
        />
      </header>
    </div>
    <div
      v-if="editing"
      class="mx-auto min-h-0 w-full max-w-3xl flex-1 px-4 pt-2 pb-3"
    >
      <NoteEditor ref="editor" :key="note.id" v-model="editContent" />
    </div>
    <div
      v-else
      ref="body"
      tabindex="-1"
      class="min-h-0 flex-1 overflow-y-auto px-4 pb-8 sm:px-6"
    >
      <div
        class="mx-auto w-full max-w-3xl pt-5 [@media(max-height:600px)]:pt-2"
      >
        <UAlert
          v-if="!job?.unsaved && note.status === 'failed' && note.error"
          class="mb-5"
          title="Could not finish these notes"
          :description="note.error"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
        />
        <UAlert
          v-if="job?.unsaved"
          class="mb-5"
          title="These notes were not saved"
          :description="job.error || 'The generated text is only available in this window.'"
          color="warning"
          variant="subtle"
          :actions="[
            { label: 'Retry save', disabled:job.recovering, onClick: retryStored },
            { label: copied?'Copied':'Copy text', disabled:!note.content, onClick: copy },
            { label: 'Discard temporary result', disabled:job.recovering, onClick: discardTemporary },
          ]"
        />

        <UChatReasoning
          v-if="job && generating && phase === 'thinking'"
          :text="job.reasoning"
          streaming
          unmount-on-hide
          :auto-open="false"
          icon="i-lucide-brain"
          :ui="{
          root: 'mb-3',
          body: 'ml-1 max-h-72 border-l border-default pl-4 text-muted',
        }"
        >
          <AppMarkdown :text="job.reasoning" streaming />
        </UChatReasoning>

        <p v-if="continuable" class="mb-4 text-xs text-muted">
          Continue from the last completed part. The unfinished part will be
          regenerated.
        </p>
        <UChatShimmer
          v-if="generating && !note.content && phase !== 'thinking'"
          text="Writing notes…"
          class="text-sm"
        />
        <AppMarkdown
          v-else-if="note.content"
          :text="note.content"
          :streaming="generating"
        />
        <p v-else-if="!generating" class="text-sm text-dimmed">
          These notes are empty.
        </p>
      </div>
    </div>

    <NotePdfModal v-if="pdfOpen" v-model:open="pdfOpen" :note="note" />
    <UModal
      v-model:open="discardOpen"
      title="Discard unsaved edits?"
      :content="{onCloseAutoFocus: event => { if(editing) {event.preventDefault(); focusEditor()} }}"
      :ui="{footer:'justify-end'}"
      ><template #footer
        ><UButton
          color="neutral"
          variant="outline"
          label="Keep editing"
          @click="discardOpen=false"
        /><UButton
          color="error"
          label="Discard"
          @click="discardOpen=false;cancelEdit()"
        /></template
      ></UModal
    >
    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete notes?"
      :description="`“${note.title}” will be permanently deleted.`"
      @confirm="remove"
    />
  </article>
</template>
