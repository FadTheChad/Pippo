<script setup lang="ts">
import type { DropdownMenuItem } from "@nuxt/ui";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useIntervalFn, useNow } from "@vueuse/core";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { type BookDto, useLibrary } from "../../composables/useLibrary";
import { useWindowState } from "../../composables/useWindowState";
import { notify, notifyError } from "../../lib/notify";

const {
  books,
  importing,
  rowKey,
  loaded,
  loadError,
  load,
  import: importBooks,
  pickAndImport,
  openBook,
  askDelete,
  askRename,
} = useLibrary();
const { isTauri } = useWindowState();
const now = useNow({ scheduler: (cb) => useIntervalFn(cb, 60_000) });
const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const search = ref("");
const sortOptions = ["Recent", "Title", "Author", "Newest added"];
const sort = ref("Recent");
const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});
const visibleBooks = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  const matches = query
    ? books.value.filter((book) =>
        [book.title, book.author, book.fileName].some((field) =>
          field?.toLocaleLowerCase().includes(query),
        ),
      )
    : books.value;
  // The shared shelf is already in recent order. Never reorder it for other views.
  if (sort.value === "Recent") return matches;
  const result = query ? matches : matches.slice();
  if (sort.value === "Newest added")
    return result.sort((a, b) => (b.createdAt ?? 0) - (a.createdAt ?? 0));
  const byAuthor = sort.value === "Author";
  return result.sort((a, b) => {
    if (byAuthor) {
      if (!a.author !== !b.author) return a.author ? -1 : 1;
      const order = collator.compare(a.author ?? "", b.author ?? "");
      if (order) return order;
    }
    return collator.compare(a.title, b.title);
  });
});
const rows = computed(() => [
  ...importing.value.map((p) => ({ key: p.id, pending: p, book: null })),
  ...visibleBooks.value.map((book) => ({
    key: rowKey(book.id),
    pending: null,
    book,
    actions: menu(book),
  })),
]);

function relativeDate(timestamp: number) {
  const delta = (timestamp - now.value.getTime()) / 1000;
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31_536_000],
    ["month", 2_592_000],
    ["week", 604_800],
    ["day", 86_400],
    ["hour", 3_600],
    ["minute", 60],
  ];
  for (const [unit, seconds] of units) {
    if (Math.abs(delta) >= seconds) {
      return relative.format(Math.round(delta / seconds), unit);
    }
  }
  return relative.format(Math.round(delta), "second");
}

function metadata(book: BookDto) {
  return [
    book.author,
    book.pageCount === null
      ? null
      : `${book.pageCount} ${book.pageCount === 1 ? "page" : "pages"}`,
    book.sectionCount === null
      ? null
      : `${book.sectionCount} ${book.sectionCount === 1 ? "section" : "sections"}`,
    book.noteCount === null
      ? null
      : `${book.noteCount} ${book.noteCount === 1 ? "note" : "notes"}`,
    book.updatedAt === null ? null : relativeDate(book.updatedAt),
  ]
    .filter(Boolean)
    .join(" · ");
}

function openBookView(book: BookDto, event: MouseEvent) {
  const newTab = event.button === 1 || event.ctrlKey || event.metaKey;
  void openBook(book.id, { newTab });
}

function menu(book: BookDto) {
  return [
    [
      {
        label: "Open",
        icon: "i-lucide-book-open",
        onSelect: () => openBook(book.id),
      },
      {
        label: "Open in new tab",
        icon: "i-lucide-square-plus",
        onSelect: () => openBook(book.id, { newTab: true }),
      },
      {
        label: "Rename",
        icon: "i-lucide-pencil",
        onSelect: () => askRename(book),
      },
    ],
    [
      {
        label: "Delete book",
        icon: "i-lucide-trash-2",
        color: "error",
        onSelect: () => askDelete(book),
      },
    ],
  ] satisfies DropdownMenuItem[][];
}

let unlisten: (() => void | Promise<void>) | undefined;
let disposed = false;

onMounted(async () => {
  if (!isTauri) return;
  try {
    const off = await getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== "drop") return;
      const paths = payload.paths.filter((path) => /\.pdf$/i.test(path));
      if (paths.length < payload.paths.length) {
        notify({ title: "Only PDF files can be imported", color: "warning" });
      }
      if (paths.length) void importBooks(paths);
    });
    if (disposed) await off();
    else unlisten = off;
  } catch (error) {
    notifyError("Could not enable PDF drag and drop", error);
  }
});

onBeforeUnmount(() => {
  disposed = true;
  if (unlisten) void unlisten();
});
</script>

<template>
  <UDashboardPanel
    id="library"
    :ui="{
      root: 'h-full min-h-0 overflow-hidden',
      body: 'min-h-0 gap-0 overflow-hidden p-0 sm:gap-0 sm:p-0',
    }"
  >
    <template #header>
      <UDashboardNavbar title="Library">
        <template #right>
          <UButton
            icon="i-lucide-upload"
            label="Import PDF"
            size="sm"
            @click="pickAndImport"
          />
        </template>
      </UDashboardNavbar>
    </template>

    <template #body>
      <div
        v-if="loaded && !loadError && books.length"
        class="flex items-center gap-2 px-5 pt-4 sm:px-8"
      >
        <UInput
          v-model="search"
          icon="i-lucide-search"
          placeholder="Search books"
          aria-label="Search books"
          size="sm"
          variant="subtle"
          class="min-w-0 flex-1"
          @keydown.esc="search = ''"
        >
          <template v-if="search" #trailing>
            <UButton
              color="neutral"
              variant="link"
              size="xs"
              icon="i-lucide-x"
              aria-label="Clear book search"
              @click="search = ''"
            />
          </template>
        </UInput>
        <USelect
          v-model="sort"
          :items="sortOptions"
          aria-label="Sort books by"
          icon="i-lucide-arrow-down-wide-narrow"
          size="sm"
          variant="subtle"
          class="w-36"
        />
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto bg-default px-5 py-5 sm:px-8">
        <div v-if="loadError" class="flex items-center gap-3 text-sm">
          <p class="text-muted">Could not load your library.</p>
          <UButton
            color="neutral"
            variant="outline"
            size="xs"
            label="Retry"
            @click="load()"
          />
        </div>
        <div v-else-if="!loaded" class="flex flex-col gap-4" role="status">
          <span class="sr-only">Loading library…</span>
          <USkeleton v-for="i in 3" :key="i" class="h-12 w-full" />
        </div>
        <p
          v-else-if="!books.length && !importing.length"
          class="text-sm text-muted"
        >
          No books yet.
          <UButton
            color="neutral"
            variant="link"
            size="sm"
            label="Import a PDF"
            class="px-1"
            @click="pickAndImport"
          />
        </p>
        <p v-else-if="!rows.length" class="text-sm text-muted" role="status">
          No matching books.
        </p>
        <TransitionGroup
          v-else
          name="shelf"
          tag="ul"
          class="relative divide-y divide-default"
        >
          <li v-for="row in rows" :key="row.key" class="group relative">
            <div
              v-if="row.pending"
              class="flex items-center gap-3 py-3 text-sm text-muted"
              role="status"
            >
              <UIcon
                v-if="row.pending.status==='Importing'"
                name="i-lucide-loader-circle"
                class="size-4 shrink-0 motion-safe:animate-spin"
              />
              <span class="min-w-0 flex-1 truncate">{{
                row.pending.fileName
              }}</span>
              <span class="shrink-0 text-xs">{{ row.pending.status }}</span>
            </div>
            <UContextMenu v-else-if="row.book" :items="row.actions">
              <div>
                <button
                  type="button"
                  class="flex w-full min-w-0 flex-col gap-1 rounded-md px-2 py-3 pr-10 text-left transition-colors hover:bg-elevated/60"
                  :class="{'shelf-arrival':typeof row.key==='number'}"
                  @click="openBookView(row.book, $event)"
                  @auxclick.prevent="$event.button === 1 && openBookView(row.book, $event)"
                  @mousedown.middle.prevent
                >
                  <span class="truncate text-sm font-medium text-highlighted">{{
                    row.book.title
                  }}</span>
                  <span class="truncate text-xs text-muted">{{
                    metadata(row.book)
                  }}</span>
                </button>
                <UDropdownMenu :items="row.actions" :content="{ align: 'end' }">
                  <UButton
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    icon="i-lucide-ellipsis"
                    :aria-label="`Book actions: ${row.book.title}`"
                    class="absolute top-1/2 right-1 -translate-y-1/2 transition-opacity [@media(hover:hover)]:opacity-0 [@media(hover:hover)]:group-focus-within:opacity-100 [@media(hover:hover)]:group-hover:opacity-100 [@media(hover:hover)]:data-[state=open]:opacity-100"
                  />
                </UDropdownMenu>
              </div>
            </UContextMenu>
          </li>
        </TransitionGroup>
      </div>
    </template>
  </UDashboardPanel>
</template>

<style scoped>
.shelf-move,
.shelf-enter-active,
.shelf-leave-active {
  transition:
    opacity var(--motion-normal),
    transform var(--motion-layout) var(--ease-soft);
}
.shelf-enter-from,
.shelf-leave-to {
  opacity: 0;
  transform: translateY(3px);
}
.shelf-leave-active {
  position: absolute;
  width: 100%;
  pointer-events: none;
}
.shelf-arrival {
  animation: received var(--motion-dock) var(--ease-soft);
}
@keyframes received {
  from {
    background: color-mix(in srgb, var(--ui-primary) 12%, transparent);
  }
  to {
    background: transparent;
  }
}
</style>
