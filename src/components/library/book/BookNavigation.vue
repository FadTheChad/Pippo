<script setup lang="ts">
import type { NoteSummary, SectionDto } from "../../../bindings";
import type { NoteSelection } from "../../../lib/notes";
import BookNotesList from "./BookNotesList.vue";
import BookSectionTree from "./BookSectionTree.vue";

defineProps<{
  sections: SectionDto[];
  notes: NoteSummary[];
  activeSectionId: string | null;
  activeNoteId: string | null;
}>();
const selection = defineModel<NoteSelection>("selection", { required: true });
const emit = defineEmits<{ read: [id: string]; note: [id: string] }>();
</script>
<template>
  <div class="flex h-full min-h-0 flex-col">
    <BookSectionTree
      v-model:selection="selection"
      :sections="sections"
      :active-section-id="activeNoteId?null:activeSectionId"
      @read="emit('read',$event)"
    /><BookNotesList
      :notes="notes"
      :active-note-id="activeNoteId"
      @open="emit('note',$event)"
    />
  </div>
</template>
