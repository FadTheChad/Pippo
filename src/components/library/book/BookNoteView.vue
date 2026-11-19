<script setup lang="ts">
import { save as chooseSavePath } from "@tauri-apps/plugin-dialog";
import type { UIMessage } from "ai";
import { computed, onScopeDispose, ref, watch } from "vue";
import { commands, type NoteDto } from "../../../bindings";
import { type NoteProgress, noteProgressText } from "../../../lib/notes";
import { notify, notifyError } from "../../../lib/notify";
import ChatMessageContent from "../../ChatMessageContent.vue";
import DeleteConfirmModal from "../../DeleteConfirmModal.vue";

const props = defineProps<{
  note: NoteDto;
  progress?: NoteProgress | null;
  streamError?: string;
}>();
const emit = defineEmits<{
  saved: [id: string, title: string, content: string];
  deleted: [id: string];
}>();

const editing = ref(false);
const editTitle = ref("");
const editContent = ref("");
const saving = ref(false);
const exporting = ref(false);
const deleteOpen = ref(false);
const deleting = ref(false);
const copied = ref(false);
let copyTimer: ReturnType<typeof setTimeout> | undefined;

const generating = computed(() => props.note.status === "generating");
const progressText = computed(() => noteProgressText(props.progress));
const message = computed<UIMessage>(() => ({
  id: props.note.id,
  role: "assistant",
  parts: [{ type: "text", text: props.note.content }],
}));

watch(
  () => props.note.id,
  () => {
    editing.value = false;
    copied.value = false;
    clearTimeout(copyTimer);
  },
);

function startEdit() {
  if (generating.value) return;
  editTitle.value = props.note.title;
  editContent.value = props.note.content;
  editing.value = true;
}

async function saveEdit() {
  const title = editTitle.value.trim();
  if (!title || saving.value) return;
  saving.value = true;
  try {
    const result = await commands.saveNote(
      props.note.id,
      title,
      editContent.value,
    );
    if (result.status === "error") throw result.error;
    editing.value = false;
    emit("saved", props.note.id, title, editContent.value);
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

function exportName(title: string) {
  const base = title.replace(/[<>:"/\\|?*]/g, "-").trim();
  return `${base || "notes"}.md`;
}

async function exportNote() {
  if (exporting.value || generating.value) return;
  exporting.value = true;
  try {
    const path = await chooseSavePath({
      defaultPath: exportName(props.note.title),
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (!path) return;
    const result = await commands.exportNoteToFile(props.note.id, path);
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
    const result = await commands.deleteNote(props.note.id);
    if (result.status === "error") throw result.error;
    emit("deleted", props.note.id);
  } catch (error) {
    notifyError("Could not delete notes", error);
  } finally {
    deleting.value = false;
  }
}

onScopeDispose(() => clearTimeout(copyTimer));
</script>

<template>
  <article class="h-full overflow-y-auto px-6 py-8 sm:px-10">
    <div class="mx-auto w-full max-w-3xl">
      <header class="mb-7 border-b border-default pb-4">
        <UInput
          v-if="editing"
          v-model="editTitle"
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
                  ? `Writing notes · ${progressText}`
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
            <UButton
              icon="i-lucide-download"
              color="neutral"
              variant="ghost"
              size="xs"
              aria-label="Export notes"
              :loading="exporting"
              :disabled="generating"
              @click="exportNote"
            />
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

      <UAlert
        v-if="streamError"
        class="mb-5"
        title="Could not finish these notes"
        :description="streamError"
        color="error"
        variant="subtle"
        icon="i-lucide-circle-alert"
      />

      <div v-if="editing" class="flex flex-col gap-3">
        <UTextarea
          v-model="editContent"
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
            @click="editing = false"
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
        v-else-if="generating && !note.content"
        text="Writing notes…"
        class="text-sm"
      />
      <ChatMessageContent
        v-else-if="note.content"
        :message="message"
        :streaming="generating"
      />
      <p v-else class="text-sm text-dimmed">These notes are empty.</p>
    </div>

    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete notes?"
      :description="`“${note.title}” will be permanently deleted.`"
      @confirm="remove"
    />
  </article>
</template>
