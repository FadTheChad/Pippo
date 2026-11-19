<script setup lang="ts">
import type { BookDto } from "../../bindings";
import { relativeTime, wantsNewTab } from "./dashboard";

defineProps<{ items: BookDto[]; now: Date }>();
const emit = defineEmits<{ open: [id: string, newTab: boolean] }>();

function onClick(event: MouseEvent, id: string) {
  emit("open", id, wantsNewTab(event));
}

function onAuxClick(event: MouseEvent, id: string) {
  if (event.button !== 1) return;
  event.preventDefault();
  emit("open", id, true);
}
</script>

<template>
  <section class="flex min-w-0 flex-col gap-1.5" aria-label="Recent books">
    <h2 class="px-2 text-xs font-medium text-dimmed">Books</h2>
    <ul class="flex flex-col">
      <li v-for="book in items" :key="book.id">
        <button
          type="button"
          class="flex w-full min-w-0 items-baseline gap-3 rounded-md px-2 py-1.5 text-left text-sm text-default transition-colors hover:bg-elevated/60 hover:text-highlighted"
          @click="onClick($event, book.id)"
          @mousedown.middle.prevent
          @auxclick="onAuxClick($event, book.id)"
        >
          <span class="min-w-0 flex-1 truncate">{{ book.title }}</span>
          <span
            v-if="book.pageCount != null"
            class="shrink-0 text-xs text-dimmed tabular-nums"
          >
            {{ book.pageCount }} {{ book.pageCount === 1 ? "page" : "pages" }}
          </span>
          <time
            class="shrink-0 text-xs text-dimmed tabular-nums"
            :datetime="
              book.updatedAt ? new Date(book.updatedAt).toISOString() : undefined
            "
          >
            {{ relativeTime(book.updatedAt ?? book.createdAt, now) }}
          </time>
        </button>
      </li>
    </ul>
  </section>
</template>
