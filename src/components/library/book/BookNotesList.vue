<script setup lang="ts">
import { computed, useTemplateRef, watch } from "vue";
import type { NoteSummary } from "../../../bindings";
import type { NoteActions } from "../../../composables/useBookNotes";
import {
  hasNoteDraft,
  isSavingNote,
  provisionalId,
} from "../../../composables/useNoteDraft";
import { readerState } from "../../../composables/useStudyState";

const props = defineProps<{
  notes: NoteSummary[];
  bookId: string;
  error?: string;
  loading?: boolean;
  noteActions: NoteActions;
  activeNoteId?: string | null;
}>();
const emit = defineEmits<{
  open: [noteId: string];
  create: [];
  retry: [];
  edit: [noteId: string];
}>();
const workspace = readerState(props.bookId);
const list = useTemplateRef<HTMLElement>("list");
watch(
  list,
  (el) => {
    if (el) el.scrollTop = workspace.notesScroll;
  },
  { flush: "post" },
);
function rememberScroll(event: Event) {
  workspace.notesScroll = (event.target as HTMLElement).scrollTop;
}
let openingEditor = false;
function restoreFocus(event: Event) {
  if (openingEditor) event.preventDefault();
  openingEditor = false;
}
function actions(note: NoteSummary) {
  const items = [
    {
      label: "Open",
      icon: "i-lucide-notebook",
      onSelect: () => emit("open", note.id),
    },
  ];
  if (note.status !== "generating" && !props.noteActions.job(note.id)) {
    items.push({
      label: "Edit",
      icon: "i-lucide-pencil",
      onSelect: () => {
        openingEditor = true;
        emit("edit", note.id);
      },
    });
    if (props.noteActions.askable(note.id)) {
      items.push({
        label: "Ask about note",
        icon: "i-lucide-message-square",
        onSelect: () => props.noteActions.askNote(note.id),
      });
    }
  }
  return items;
}

const rows = computed(() =>
  props.notes.map((note) => ({
    note,
    items: actions(note),
    state: status(note),
  })),
);

function date(note: NoteSummary) {
  return new Date(note.updatedAt).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
  });
}

function status(note: NoteSummary) {
  const job = props.noteActions.job(note.id);
  if (job?.unsaved) return "Not saved";
  if (note.status === "generating")
    return job && job.status !== "generating" ? "Saving…" : "Writing";
  if (isSavingNote(note.id)) return "Saving…";
  if (note.id === provisionalId(props.bookId)) return "Draft";
  if (hasNoteDraft(note.id)) return "Unsaved";
  if (note.status === "failed") return "Failed";
  if (note.status === "cancelled") return "Stopped";
  return "";
}
</script>

<template>
  <section
    class="flex h-[35%] min-h-28 shrink-0 flex-col border-t border-default"
    aria-label="Notes"
  >
    <div class="flex items-center justify-between pl-4 pr-2 pt-2 pb-1">
      <h2 class="text-sm font-semibold text-highlighted">Notes</h2>
      <UButton
        :label="hasNoteDraft(provisionalId(bookId)) || isSavingNote(provisionalId(bookId)) ? 'Open draft' : 'New note'"
        icon="i-lucide-plus"
        variant="ghost"
        color="neutral"
        size="xs"
        @click="emit('create')"
      />
    </div>
    <div
      v-if="error"
      role="alert"
      class="flex items-center justify-between gap-1 px-3 text-xs text-error"
    >
      <span :title="error">Could not load notes.</span>
      <UButton
        label="Retry"
        color="neutral"
        variant="ghost"
        size="xs"
        @click="emit('retry')"
      />
    </div>
    <p v-else-if="loading" role="status" class="px-4 py-2 text-xs text-muted">
      Loading notes…
    </p>
    <p v-else-if="!props.notes.length" class="px-4 py-2 text-xs text-muted">
      No notes yet.
    </p>
    <ul
      v-if="notes.length"
      ref="list"
      class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2"
      @scroll.passive="rememberScroll"
    >
      <li
        v-for="{ note, items, state } in rows"
        :key="note.id"
        class="group relative"
      >
        <UContextMenu
          :items="items"
          :content="{onCloseAutoFocus:restoreFocus}"
          @update:open="noteActions.checkMenu(note,$event)"
        >
          <button
            type="button"
            class="w-full min-w-0 rounded-md py-2 pr-9 pl-2.5 text-left transition-colors"
            :class="
            activeNoteId === note.id
              ? 'bg-selected text-highlighted'
              : 'text-default hover:bg-hover hover:text-highlighted'
          "
            :aria-current="activeNoteId === note.id ? 'true' : undefined"
            :title="note.title"
            @click="emit('open', note.id)"
          >
            <span
              class="block truncate text-sm"
              :class="{'font-medium':activeNoteId === note.id}"
            >
              {{ note.title || "Untitled notes" }}
            </span>
            <span class="mt-0.5 flex items-center gap-1.5 text-xs text-muted">
              <UIcon
                v-if="note.status === 'generating'"
                name="i-lucide-loader-circle"
                class="size-3 animate-spin text-primary motion-reduce:animate-none"
                aria-hidden="true"
              />
              <span
                v-if="state"
                :class="state === 'Failed' ? 'text-error' : ''"
              >
                {{ state }}
              </span>
              <span v-if="state" aria-hidden="true">·</span>
              <time :datetime="new Date(note.updatedAt).toISOString()">
                {{ date(note) }}
              </time>
            </span>
          </button>
        </UContextMenu>
        <UDropdownMenu
          :items="items"
          :content="{onCloseAutoFocus:restoreFocus}"
          @update:open="noteActions.checkMenu(note,$event)"
        >
          <UButton
            icon="i-lucide-ellipsis"
            :aria-label="`Note actions: ${note.title}`"
            variant="ghost"
            color="neutral"
            size="xs"
            class="compact-action absolute top-1/2 right-1 -translate-y-1/2 text-muted"
          />
        </UDropdownMenu>
      </li>
    </ul>
  </section>
</template>
