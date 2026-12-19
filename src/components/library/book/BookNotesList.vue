<script setup lang="ts">
import { computed } from "vue";
import type { NoteSummary } from "../../../bindings";
import type { NoteActions } from "../../../composables/useBookNotes";
import { hasNoteDraft, isSavingNote } from "../../../composables/useNoteDraft";

const props = defineProps<{
  notes: NoteSummary[];
  noteActions: NoteActions;
  activeNoteId?: string | null;
}>();
const emit = defineEmits<{
  open: [noteId: string];
  create: [];
  edit: [noteId: string];
}>();
function actions(note: NoteSummary) {
  const items = [
    {
      label: "Open",
      icon: "i-lucide-notebook",
      onSelect: () => emit("open", note.id),
    },
  ];
  if (note.status !== "generating") {
    items.push({
      label: "Edit",
      icon: "i-lucide-pencil",
      onSelect: () => emit("edit", note.id),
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
  if (note.status === "generating") return "Writing";
  if (isSavingNote(note.id)) return "Saving…";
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
      <h2 class="text-xs font-medium text-dimmed">Notes</h2>
      <UButton
        label="New note"
        icon="i-lucide-plus"
        variant="ghost"
        color="neutral"
        size="xs"
        @click="emit('create')"
      />
    </div>
    <p v-if="!props.notes.length" class="px-4 py-2 text-xs text-dimmed">
      No notes yet.
    </p>
    <ul v-else class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2">
      <li
        v-for="{ note, items, state } in rows"
        :key="note.id"
        class="group relative"
      >
        <UContextMenu
          :items="items"
          @update:open="noteActions.checkMenu(note,$event)"
        >
          <button
            type="button"
            class="w-full min-w-0 rounded-md py-2 pr-9 pl-2.5 text-left transition-colors"
            :class="
            activeNoteId === note.id
              ? 'bg-elevated text-highlighted'
              : 'text-default hover:bg-elevated/60 hover:text-highlighted'
          "
            @click="emit('open', note.id)"
          >
            <span class="block truncate text-xs font-medium">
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
          @update:open="noteActions.checkMenu(note,$event)"
        >
          <UButton
            icon="i-lucide-ellipsis"
            aria-label="Note actions"
            variant="ghost"
            color="neutral"
            size="xs"
            class="absolute top-1/2 right-1 -translate-y-1/2 [@media(hover:hover)]:opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100"
          />
        </UDropdownMenu>
      </li>
    </ul>
  </section>
</template>
