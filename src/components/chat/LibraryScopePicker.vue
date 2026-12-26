<script setup lang="ts">
import type { DropdownMenuItem } from "@nuxt/ui";
import { computed, ref } from "vue";
import type { LibraryScope } from "../../bindings";
import { useLibrary } from "../../composables/useLibrary";
import { chatContext, setContext } from "../../composables/useStudyState";

const props = defineProps<{ contextId: string; disabled?: boolean }>();
const { books } = useLibrary();
const context = computed(() => chatContext(props.contextId));
const scope = computed(() => context.value.library);
const search = ref("");
const selected = computed(
  () => new Set(scope.value.mode === "selected" ? scope.value.books : []),
);
const label = computed(() =>
  scope.value.mode === "off"
    ? "Library off"
    : scope.value.mode === "all"
      ? "All books"
      : scope.value.books.length === 1
        ? (books.value.find(
            (b) =>
              scope.value.mode === "selected" && b.id === scope.value.books[0],
          )?.title ?? "Selected book")
        : `${scope.value.books.length} books`,
);
function choose(library: LibraryScope) {
  const attached = context.value.attachment;
  setContext(props.contextId, {
    library,
    attachment:
      attached &&
      (library.mode === "all" ||
        (library.mode === "selected" &&
          library.books.includes(attached.bookId)))
        ? attached
        : undefined,
  });
}
const items = computed<DropdownMenuItem[][]>(() => [
  [
    {
      label: "Library off",
      type: "checkbox",
      checked: scope.value.mode === "off",
      onSelect: () => choose({ mode: "off" }),
    },
    {
      label: "All books",
      type: "checkbox",
      checked: scope.value.mode === "all",
      onSelect: () => choose({ mode: "all" }),
    },
  ],
  books.value.map((b) => ({
    label: b.title,
    description: b.author || undefined,
    fileName: b.fileName,
    type: "checkbox",
    checked: selected.value.has(b.id),
    onSelect: (e: Event) => {
      e.preventDefault();
      const ids = scope.value.mode === "selected" ? scope.value.books : [];
      const next = ids.includes(b.id)
        ? ids.filter((id) => id !== b.id)
        : [...ids, b.id];
      choose(next.length ? { mode: "selected", books: next } : { mode: "off" });
    },
  })),
]);
</script>
<template
  ><UDropdownMenu
    v-if="books.length || scope.mode !== 'off'"
    v-model:search-term="search"
    :filter="{ placeholder: 'Search books', icon: 'i-lucide-search' }"
    :filter-fields="['label', 'description', 'fileName']"
    :items="items"
    :content="{side:'top',align:'start'}"
    :ui="{content:'w-72 max-w-[calc(100vw-2rem)] max-h-(--reka-dropdown-menu-content-available-height)',viewport:'min-h-0 max-h-72 overflow-y-auto'}"
    @update:open="!$event && (search = '')"
    ><UButton
      :disabled="disabled"
      color="neutral"
      variant="ghost"
      size="xs"
      icon="i-lucide-book-open"
      :aria-label="`Library access: ${label}`"
      class="min-w-0 max-w-40"
      ><span class="truncate">{{ label }}</span></UButton
    ></UDropdownMenu
  ></template
>
