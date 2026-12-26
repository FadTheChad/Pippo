<script setup lang="ts">
import type { NoteSummary, SectionDto } from "../../../bindings";
import type { NoteActions } from "../../../composables/useBookNotes";
import type { NoteSelection } from "../../../lib/notes";
import BookNotesList from "./BookNotesList.vue";
import BookSectionTree from "./BookSectionTree.vue";

defineProps<{
  bookId: string;
  sections: SectionDto[];
  notes: NoteSummary[];
  notesError: string;
  notesLoading: boolean;
  noteActions: NoteActions;
  following: boolean;
  activeSectionId: string | null;
  activeNoteId: string | null;
}>();
const selection = defineModel<NoteSelection>("selection", { required: true });
const emit = defineEmits<{
  read: [id: string];
  note: [id: string];
  create: [];
  edit: [id: string];
  follow: [];
  retry: [];
}>();
</script>
<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="flex items-center justify-between gap-1 px-2 pt-2">
      <h2 class="pl-1 text-sm font-semibold text-highlighted">Chapters</h2>
      <UButton
        size="xs"
        variant="ghost"
        color="neutral"
        :label="following ? 'Following' : 'Follow'"
        aria-label="Follow current section"
        :aria-pressed="following"
        :title="following ? 'Stop selecting the current section for notes' : 'Select the current section for notes'"
        icon="i-lucide-locate"
        :disabled="!activeSectionId"
        @click="emit('follow')"
      />
    </div>
    <BookSectionTree
      :book-id="bookId"
      v-model:selection="selection"
      :sections="sections"
      :active-section-id="activeSectionId"
      @read="emit('read',$event)"
    /><BookNotesList
      :notes="notes"
      :book-id="bookId"
      :error="notesError"
      :loading="notesLoading"
      @retry="emit('retry')"
      :note-actions="noteActions"
      :active-note-id="activeNoteId"
      @open="emit('note',$event)"
      @create="emit('create')"
      @edit="emit('edit',$event)"
    />
  </div>
</template>
