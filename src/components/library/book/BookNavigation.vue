<script setup lang="ts">
import type { NoteSummary, SectionDto } from "../../../bindings";
import type { NoteSelection } from "../../../lib/notes";
import BookNotesList from "./BookNotesList.vue";
import BookSectionTree from "./BookSectionTree.vue";

defineProps<{
  bookId: string;
  sections: SectionDto[];
  notes: NoteSummary[];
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
}>();
</script>
<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="flex justify-end px-2 pt-1">
      <UButton
        size="xs"
        variant="ghost"
        color="neutral"
        label="Follow current section"
        icon="i-lucide-locate"
        :disabled="!activeSectionId"
        @click="emit('follow')"
      />
    </div>
    <BookSectionTree
      :book-id="bookId"
      v-model:selection="selection"
      :sections="sections"
      :active-section-id="activeNoteId?null:activeSectionId"
      @read="emit('read',$event)"
    /><BookNotesList
      :notes="notes"
      :active-note-id="activeNoteId"
      @open="emit('note',$event)"
      @create="emit('create')"
      @edit="emit('edit',$event)"
    />
  </div>
</template>
