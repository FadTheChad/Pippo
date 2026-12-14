<script setup lang="ts">
import { save as chooseSavePath } from "@tauri-apps/plugin-dialog";
import type { UIMessage } from "ai";
import { computed, onScopeDispose, ref, watch } from "vue";
import { commands, type NoteDto } from "../../../bindings";
import { useNoteDraft } from "../../../composables/useNoteDraft";
import type { NoteJob } from "../../../composables/useNoteJobs";
import {
  exportFileName,
  type NoteProgress,
  noteProgressText,
} from "../../../lib/notes";
import { notify, notifyError } from "../../../lib/notify";
import ChatMessageContent from "../../ChatMessageContent.vue";
import DeleteConfirmModal from "../../DeleteConfirmModal.vue";
import NotePdfModal from "./NotePdfModal.vue";

const props = defineProps<{
  note: NoteDto;
  progress?: NoteProgress | null;
  phase?: NoteJob["phase"];
  reasoning?: string;
}>();
const emit = defineEmits<{
  saved: [id: string, title: string, content: string];
  deleted: [id: string];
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
const pdfOpen = ref(false);
const deleteOpen = ref(false);
const deleting = ref(false);
const copied = ref(false);
let copyTimer: ReturnType<typeof setTimeout> | undefined;

const generating = computed(() => props.note.status === "generating");
const progressText = computed(() => noteProgressText(props.progress));
const message = computed<UIMessage>(() => ({
  id: props.note.id,
  role: "assistant",
  parts: [
    {
      type: "text",
      text: props.note.content,
      state: generating.value ? "streaming" : "done",
    },
  ],
}));

watch(
  () => props.note.id,
  () => {
    pdfOpen.value = false;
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
    const path = await chooseSavePath({
      defaultPath: exportFileName(props.note.title, "md"),
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (!path) return;
    const result = await commands.exportNoteToFile(id, path);
    if (result.status === "error") throw result.error;
    notify({ title: "Notes exported", description: path, color: "success" });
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
    <div class="shrink-0 px-6 pt-8 sm:px-10">
      <header class="mx-auto w-full max-w-3xl border-b border-default pb-4">
        <UInput
          v-if="editing"
          v-model="editTitle"
          :disabled="saving"
          aria-label="Note title"
          class="w-full"
          :maxlength="200"
        />
        <div v-else class="flex items-start justify-between gap-4">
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

          <div class="flex shrink-0 items-center gap-0.5">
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
          :model-value="progress ? progress.index + 1 : null"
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
          <p class="whitespace-pre-wrap">{{ reasoning }}</p>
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
              @click="discard()"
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
        <ChatMessageContent
          v-else-if="note.content"
          :message="message"
          :streaming="generating"
        />
        <p v-else-if="!generating" class="text-sm text-dimmed">
          These notes are empty.
        </p>
      </div>
    </div>

    <NotePdfModal v-model:open="pdfOpen" :note="note" />
    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete notes?"
      :description="`“${note.title}” will be permanently deleted.`"
      @confirm="remove"
    />
  </article>
</template>
