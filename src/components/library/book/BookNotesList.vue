<script setup lang="ts">
import type { NoteDto } from "../../../bindings";

const props = defineProps<{
  notes: NoteDto[];
  activeNoteId?: string | null;
}>();
const emit = defineEmits<{ open: [noteId: string] }>();

function stamp(note: NoteDto) {
  return note.updatedAt ?? note.createdAt ?? 0;
}

function date(note: NoteDto) {
  const timestamp = stamp(note);
  if (!timestamp) return "";
  return new Date(timestamp).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
  });
}

function status(note: NoteDto) {
  if (note.status === "generating") return "Writing";
  if (note.status === "failed") return "Failed";
  if (note.status === "cancelled") return "Stopped";
  return "";
}
</script>

<template>
  <section
    class="flex h-[35%] min-h-40 shrink-0 flex-col border-t border-default"
    aria-label="Notes"
  >
    <h2 class="px-4 pt-3 pb-1.5 text-xs font-medium text-dimmed">Notes</h2>
    <p v-if="!props.notes.length" class="px-4 py-2 text-xs text-dimmed">
      No notes yet.
    </p>
    <ul v-else class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2">
      <li v-for="note in props.notes" :key="note.id">
        <button
          type="button"
          class="w-full min-w-0 rounded-md px-2.5 py-2 text-left transition-colors"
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
          <span
            class="mt-0.5 flex items-center gap-1.5 text-[11px] text-dimmed"
          >
            <UIcon
              v-if="note.status === 'generating'"
              name="i-lucide-loader-circle"
              class="size-3 animate-spin text-primary motion-reduce:animate-none"
              aria-hidden="true"
            />
            <span
              v-if="status(note)"
              :class="note.status === 'failed' ? 'text-error' : ''"
            >
              {{ status(note) }}
            </span>
            <span v-if="status(note)" aria-hidden="true">·</span>
            <time
              :datetime="stamp(note) ? new Date(stamp(note)).toISOString() : undefined"
            >
              {{ date(note) }}
            </time>
          </span>
        </button>
      </li>
    </ul>
  </section>
</template>
