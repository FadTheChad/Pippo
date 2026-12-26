<script setup lang="ts">
import { computed } from "vue";
import { useLibrary } from "../../composables/useLibrary";
import { useStudyNavigation } from "../../composables/useStudyNavigation";
import { type Citation, citationKey } from "../../lib/sources";

const props = defineProps<{ items: Citation[] }>();
const { books } = useLibrary();
const { openSource } = useStudyNavigation();

// Only read_section and search_books include passages. A selected source
// deliberately carries provenance and counts without a second copy of its text.
function excerpt(item: Citation) {
  const text =
    "snippet" in item ? item.snippet : "text" in item ? item.text : null;
  if (typeof text !== "string") return "";
  return text.length > 240 ? `${text.slice(0, 240).trimEnd()}…` : text;
}
const sources = computed(() =>
  props.items.map((item) => {
    const book = books.value.find((book) => book.id === item.bookId);
    const pages = item.noteId
      ? "Note"
      : item.startPage === item.endPage
        ? `p. ${item.startPage}`
        : `pp. ${item.startPage}–${item.endPage}`;
    return { item, book, pages, passage: excerpt(item) };
  }),
);
</script>
<template>
  <nav aria-label="Sources" class="my-2 flex flex-wrap gap-2">
    <UTooltip
      v-for="{ item, book, pages, passage } in sources"
      :key="citationKey(item)"
      :ui="{content:'h-auto max-w-[min(24rem,calc(100vw-2rem))] whitespace-normal p-3'}"
    >
      <UButton
        :aria-disabled="!book"
        :class="{ 'text-muted': !book }"
        :aria-label="`${book?.title ?? 'Removed book'} · ${item.title} · ${pages}`"
        class="min-w-0 max-w-full"
        size="xs"
        variant="subtle"
        color="neutral"
        :icon="book ? 'i-lucide-book-open' : 'i-lucide-book-x'"
        @click="book && openSource(item.bookId,item.sectionId??null,item.startPage??null,item.noteId??null)"
      >
        <span class="truncate-label max-w-72"
          >{{ book?.title ?? 'Removed book' }}
          · {{ item.title }}</span
        >
        <span class="shrink-0 text-muted"
          ><template v-if="item.truncated">Excerpt · </template>
          {{ pages }}</span
        >
      </UButton>
      <template #content>
        <div class="space-y-1 break-words text-xs leading-relaxed">
          <p class="font-medium">
            {{ book?.title ?? 'Book removed from library' }}
          </p>
          <p>{{ item.title }} · {{ pages }}</p>
          <p v-if="item.includedChars">
            {{ item.includedChars }} of {{ item.totalChars }} characters
          </p>
          <p v-if="passage" class="line-clamp-5 pt-1">{{ passage }}</p>
        </div>
      </template>
    </UTooltip>
  </nav>
</template>
