<script setup lang="ts">
import { useLibrary } from "../../composables/useLibrary";
import { useStudyNavigation } from "../../composables/useStudyNavigation";
import { type Citation, citationKey } from "../../lib/sources";

defineProps<{ items: Citation[] }>();
const { books } = useLibrary();
const { openSource } = useStudyNavigation();
</script>
<template>
  <nav aria-label="Sources" class="my-2 flex flex-wrap gap-2">
    <UButton
      v-for="item in items"
      :key="citationKey(item)"
      :disabled="!books.some(b=>b.id===item.bookId)"
      size="xs"
      variant="subtle"
      color="neutral"
      icon="i-lucide-book-open"
      @click="openSource(item.bookId,item.sectionId??null,item.startPage??null,item.noteId??null)"
      ><span class="max-w-72 truncate"
        >{{ books.find(b=>b.id===item.bookId)?.title??'Removed book' }}
        · {{ item.title }}</span
      ><span class="text-muted">{{
        item.noteId?'Note':item.startPage===item.endPage?`p. ${item.startPage}`:`pp. ${item.startPage}–${item.endPage}`
      }}</span></UButton
    >
  </nav>
</template>
