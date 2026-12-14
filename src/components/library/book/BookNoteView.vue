<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from "vue";
import { commands, type NoteDto } from "../../../bindings";
import { useNoteDraft } from "../../../composables/useNoteDraft";
import type { NoteJob } from "../../../composables/useNoteJobs";
import { exported } from "../../../lib/export";
import { type NoteProgress, noteProgressText } from "../../../lib/notes";
import { notifyError } from "../../../lib/notify";
import AppMarkdown from "../../AppMarkdown.vue";
import DeleteConfirmModal from "../../DeleteConfirmModal.vue";
import NotePdfModal from "./NotePdfModal.vue";

const props = defineProps<{
  note: NoteDto;
  progress?: NoteProgress | null;
  phase?: NoteJob["phase"];
  reasoning?: string;
  continuable?: boolean;
}>();
const emit = defineEmits<{
  saved: [id: string, title: string, content: string];
  deleted: [id: string];
  resume: [];
  source: [];
}>();

const {
  editing,
  title: editTitle,
  content: editContent,
  start: startEdit,
  discard,
} = useNoteDraft(() => props.note);
const saving = ref(false);
const exporting = ref(false);
const discardOpen = ref(false);
const pdfOpen = ref(false);
const deleteOpen = ref(false);
const deleting = ref(false);
const copied = ref(false);
let copyTimer: ReturnType<typeof setTimeout> | undefined;

const generating = computed(() => props.note.status === "generating");
const progressText = computed(() => noteProgressText(props.progress));

watch(
  () => props.note.id,
  () => {
    pdfOpen.value = false;
    deleteOpen.value = false;
    discardOpen.value = false;
    copied.value = false;
    clearTimeout(copyTimer);
  },
);

async function saveEdit() {
  const title = editTitle.value.trim();
  if (!title || saving.value) return;
  saving.value = true;
  const id = props.note.id;
  const content = editContent.value;
  try {
    const result = await commands.saveNote(id, title, content);
    if (result.status === "error") throw result.error;
    discard(id);
    emit("saved", id, title, content);
  } catch (error) {
    notifyError("Could not save notes", error);
  } finally {
    saving.value = false;
  }
}

async function copy() {
  if (!props.note.content) return;
  try {
    await navigator.clipboard.writeText(props.note.content);
    copied.value = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copied.value = false;
    }, 1500);
  } catch (error) {
    notifyError("Could not copy notes", error);
  }
}

const exportItems = [
  {
    label: "PDF…",
    icon: "i-lucide-file-text",
    onSelect: () => {
      pdfOpen.value = true;
    },
  },
  { label: "Markdown", icon: "i-lucide-file-code", onSelect: exportNote },
];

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
    <div class="note-head shrink-0 px-4 pt-5">
      <header class="mx-auto w-full max-w-3xl border-b border-default pb-4">
        <UButton
          color="neutral"
          variant="link"
          size="xs"
          icon="i-lucide-arrow-left"
          label="Back to source"
          class="mb-2 px-0"
          @click="emit('source')"
        />
        <UInput
          v-if="editing"
          v-model="editTitle"
          :disabled="saving"
          aria-label="Note title"
          class="w-full"
          :maxlength="200"
        />
        <div v-else class="flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <h2
              class="text-xl font-light tracking-tight break-words text-highlighted"
            >
              {{ note.title || "Untitled notes" }}
            </h2>
            <p
              v-if="generating || note.status === 'failed' || note.status === 'cancelled'"
              class="mt-1.5 text-xs"
              :class="note.status === 'failed' ? 'text-error' : 'text-dimmed'"
            >
              {{
                generating
                  ? `${phase === 'thinking' ? 'Thinking' : 'Writing notes'} · ${progressText}`
                  : note.status === "failed"
                    ? "Generation failed"
                    : "Generation stopped"
              }}
            </p>
          </div>

          <div class="flex max-w-full flex-wrap items-center gap-0.5">
            <UButton
              v-if="continuable"
              size="xs"
              color="neutral"
              variant="outline"
              label="Continue notes"
              @click="emit('resume')"
            />
            <UButton
              color="neutral"
              variant="ghost"
              size="xs"
              icon="i-lucide-pencil"
              label="Edit"
              :disabled="generating"
              @click="startEdit"
            />
            <UButton
              :icon="copied ? 'i-lucide-check' : 'i-lucide-copy'"
              color="neutral"
              variant="ghost"
              size="xs"
              aria-label="Copy notes"
              :disabled="!note.content"
              @click="copy"
            />
            <UDropdownMenu
              :items="exportItems"
              :disabled="generating || exporting"
              :content="{ align: 'end' }"
            >
              <UButton
                icon="i-lucide-download"
                color="neutral"
                variant="ghost"
                size="xs"
                aria-label="Export notes"
                :loading="exporting"
                :disabled="generating"
              />
            </UDropdownMenu>
            <UButton
              icon="i-lucide-trash-2"
              color="neutral"
              variant="ghost"
              size="xs"
              aria-label="Delete notes"
              :disabled="generating"
              @click="deleteOpen = true"
            />
          </div>
        </div>

        <UProgress
          v-if="generating"
          :model-value="progress && progress.total>1 ? progress.index : null"
          :max="progress?.total || 100"
          size="2xs"
          class="mt-4"
          :get-value-text="() => progressText"
        />
      </header>
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto px-6 pb-8 sm:px-10">
      <div class="mx-auto w-full max-w-3xl pt-6">
        <UAlert
          v-if="note.status === 'failed' && note.error"
          class="mb-5"
          title="Could not finish these notes"
          :description="note.error"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
        />

        <UChatReasoning
          v-if="generating && phase === 'thinking' && reasoning"
          :text="reasoning"
          streaming
          :auto-open="false"
          icon="i-lucide-brain"
          :ui="{
          root: 'mb-3',
          body: 'ml-1 max-h-72 border-l border-default pl-4 text-muted',
        }"
        >
          <AppMarkdown :text="reasoning" streaming />
        </UChatReasoning>

        <div v-if="editing" class="flex flex-col gap-3">
          <UTextarea
            v-model="editContent"
            :disabled="saving"
            aria-label="Note Markdown"
            autoresize
            :rows="16"
            :maxrows="36"
            class="w-full"
            :ui="{ base: 'font-mono text-sm/6' }"
          />
          <div class="flex justify-end gap-2">
            <UButton
              label="Cancel"
              color="neutral"
              variant="ghost"
              size="sm"
              :disabled="saving"
              @click="editTitle!==note.title || editContent!==note.content ? discardOpen=true : discard()"
            />
            <UButton
              label="Save"
              size="sm"
              :loading="saving"
              :disabled="!editTitle.trim()"
              @click="saveEdit"
            />
          </div>
        </div>

        <UChatShimmer
          v-else-if="generating && !note.content && phase !== 'thinking'"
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

    <NotePdfModal v-model:open="pdfOpen" :note="note" />
    <UModal
      v-model:open="discardOpen"
      title="Discard unsaved edits?"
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
          @click="discardOpen=false;discard()"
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
