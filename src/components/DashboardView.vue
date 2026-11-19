<script setup lang="ts">
import {
  useElementSize,
  useIntervalFn,
  useNow,
  useWindowSize,
} from "@vueuse/core";
import { computed, useTemplateRef } from "vue";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversations } from "../composables/useConversations";
import { useLibrary } from "../composables/useLibrary";
import { useNoteJobs } from "../composables/useNoteJobs";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { useTabs } from "../composables/useTabs";
import { greeting } from "../lib/greeting";
import { useNewTabKinds } from "../lib/tabKinds";
import DashboardBookList from "./dashboard/DashboardBookList.vue";
import DashboardChatList from "./dashboard/DashboardChatList.vue";
import DashboardReplying from "./dashboard/DashboardReplying.vue";
import { pickLists, rowBudget } from "./dashboard/dashboard";
import ModelPicker from "./ModelPicker.vue";

const MAX_REPLYING = 3;
const MAX_BOOKS = 4;
// Heading, gap and two-line rows of the replying section, in pixels.
const REPLYING_HEAD = 60;
const REPLYING_ROW = 50;
const BOOK_HEAD = 52;
const BOOK_ROW = 32;

const { conversations, loaded, loadError, load } = useConversations();
const { isStreaming } = useChatSessions();
const { openChat } = useTabs();
const { books, loaded: booksLoaded, load: loadBooks, openBook } = useLibrary();
const noteJobs = useNoteJobs();
const {
  providers,
  loaded: providersLoaded,
  loadError: providersError,
  load: loadProviders,
} = useProviders();
const { openProviderSettings } = useSettings();
const kinds = useNewTabKinds();

// A minute is fine-grained enough for the greeting and relative times.
const now = useNow({ scheduler: (cb) => useIntervalFn(cb, 60_000) });
const headline = computed(() => greeting(now.value.getHours()));
const today = computed(() =>
  now.value.toLocaleDateString(undefined, {
    weekday: "long",
    day: "numeric",
    month: "long",
  }),
);

const rootEl = useTemplateRef<HTMLElement>("rootEl");
const { width } = useElementSize(rootEl);
const { height } = useWindowSize();
const split = computed(() => width.value >= 640);

const streaming = computed(() =>
  conversations.value.filter((c) => isStreaming(c.id)),
);
const replying = computed(() => streaming.value.slice(0, MAX_REPLYING));
const writing = computed(() => noteJobs.active.value);
// Books being written about are listed under "Replying now" instead.
const recentBooks = computed(() => {
  const busy = new Set(writing.value.map((job) => job.bookId));
  return books.value.filter((book) => !busy.has(book.id)).slice(0, MAX_BOOKS);
});
if (!booksLoaded.value) void loadBooks();

const shown = computed(() => {
  const activity = replying.value.length + writing.value.length;
  const reserved =
    (activity ? REPLYING_HEAD + activity * REPLYING_ROW : 0) +
    (recentBooks.value.length
      ? BOOK_HEAD + recentBooks.value.length * BOOK_ROW
      : 0);
  // Streaming chats are listed under "Replying now" instead.
  const idle = conversations.value.filter((c) => !isStreaming(c.id));
  return pickLists(idle, {
    rows: rowBudget(height.value, reserved),
    split: split.value,
  });
});
const hasChats = computed(
  () =>
    shown.value.pinned.length > 0 ||
    shown.value.recent.length > 0 ||
    replying.value.length > 0,
);

function open(id: string, newTab: boolean) {
  void openChat(id, { newTab });
}

function openBookTab(id: string, newTab: boolean) {
  void openBook(id, { newTab });
}
</script>

<template>
  <UDashboardPanel
    id="dashboard"
    :ui="{
      root: 'h-full min-h-0 overflow-hidden',
      body: 'min-h-0 gap-0 overflow-hidden p-0 sm:gap-0 sm:p-0',
    }"
  >
    <template #body>
      <div
        ref="rootEl"
        class="flex h-full min-h-0 flex-col overflow-hidden bg-default px-5 sm:px-8"
      >
        <div
          class="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col gap-10 pt-[min(12vh,6rem)]"
        >
          <header
            class="flex flex-wrap items-end justify-between gap-x-10 gap-y-4 px-2"
          >
            <div class="flex min-w-0 flex-col gap-2">
              <p
                class="text-xs font-medium tracking-wide text-dimmed uppercase"
              >
                <time :datetime="now.toISOString().slice(0, 10)">{{
                  today
                }}</time>
              </p>
              <h1
                class="text-4xl font-light tracking-tight text-balance text-highlighted sm:text-5xl"
              >
                {{ headline }}<span class="text-primary">.</span>
              </h1>
            </div>

            <nav aria-label="Start" class="-mx-2 flex flex-wrap gap-1 pb-1.5">
              <button
                v-for="k in kinds"
                :key="k.kind"
                type="button"
                class="flex items-center gap-3 rounded-md px-2 py-1 text-sm font-medium text-default transition-colors hover:bg-elevated/60 hover:text-highlighted"
                @click="k.open({ newTab: true })"
              >
                {{ k.label }}
                <span v-if="k.kbds.length" class="flex gap-0.5">
                  <UKbd
                    v-for="key in k.kbds"
                    :key="key"
                    :value="key"
                    variant="soft"
                    size="sm"
                  />
                </span>
              </button>
            </nav>
          </header>

          <div class="flex min-h-0 flex-1 flex-col gap-8 overflow-hidden pb-4">
            <DashboardReplying
              v-if="replying.length || writing.length"
              :items="replying"
              :more="streaming.length - replying.length"
              :note-jobs="writing"
              @open="open"
              @open-book="openBookTab"
            />

            <div v-if="loadError" class="flex items-center gap-3 px-2">
              <p class="text-sm text-muted">Could not load your chats.</p>
              <UButton
                color="neutral"
                variant="outline"
                size="xs"
                label="Retry"
                @click="load()"
              />
            </div>
            <div
              v-else-if="!loaded"
              class="flex flex-col gap-3 px-2 pt-1"
              role="status"
            >
              <span class="sr-only">Loading chats…</span>
              <USkeleton class="h-3 w-16" />
              <USkeleton class="h-4 w-2/3" />
              <USkeleton class="h-4 w-1/2" />
              <USkeleton class="h-4 w-3/5" />
            </div>
            <p v-else-if="!hasChats" class="px-2 text-sm text-dimmed">
              No chats yet.
            </p>
            <div
              v-else-if="shown.pinned.length || shown.recent.length"
              class="grid gap-x-8 gap-y-5"
              :class="
                split && shown.pinned.length && shown.recent.length
                  ? 'grid-cols-2'
                  : 'grid-cols-1'
              "
            >
              <DashboardChatList
                v-if="shown.pinned.length"
                label="Pinned"
                :items="shown.pinned"
                :now="now"
                @open="open"
              />
              <DashboardChatList
                v-if="shown.recent.length"
                label="Recent"
                :items="shown.recent"
                :now="now"
                @open="open"
              />
            </div>

            <DashboardBookList
              v-if="recentBooks.length"
              :items="recentBooks"
              :now="now"
              @open="openBookTab"
            />
          </div>
        </div>

        <footer
          class="mx-auto flex w-full max-w-3xl items-center justify-between gap-4 border-t border-muted py-2"
        >
          <div class="flex min-w-0 items-center gap-1">
            <USkeleton
              v-if="!providersLoaded && !providersError"
              class="mx-2 h-4 w-32"
            />
            <UButton
              v-else-if="providersError"
              color="error"
              variant="ghost"
              size="xs"
              icon="i-lucide-refresh-cw"
              label="Could not load providers. Retry"
              @click="loadProviders()"
            />
            <template v-else>
              <span
                v-if="providers.length"
                class="shrink-0 pl-2 text-xs text-dimmed"
              >
                New chats use
              </span>
              <ModelPicker />
            </template>
          </div>
          <UButton
            v-if="providersLoaded && providers.length"
            color="neutral"
            variant="link"
            size="xs"
            class="shrink-0 text-dimmed hover:text-muted"
            :label="`${providers.length} ${providers.length === 1 ? 'connection' : 'connections'}`"
            @click="openProviderSettings"
          />
        </footer>
      </div>
    </template>
  </UDashboardPanel>
</template>
