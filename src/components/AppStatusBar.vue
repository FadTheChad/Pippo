<script setup lang="ts">
import { computed, ref } from "vue";
import { useBackgroundWork } from "../composables/useBackgroundWork";
import { useChatModel } from "../composables/useChatModel";
import { useConversations } from "../composables/useConversations";
import { useDraftPromotion } from "../composables/useDraftPromotion";
import { useLibrary } from "../composables/useLibrary";
import { useProject } from "../composables/useProject";
import { useProviders } from "../composables/useProviders";
import { useTabs } from "../composables/useTabs";

const { activeTab } = useTabs();
const { books, loading: loadingBooks, loadError: booksError } = useLibrary();
const { loaded: chatsLoaded, loadError: chatsError } = useConversations();
const {
  providers,
  loaded: providersLoaded,
  loading: loadingProviders,
  loadError: providersError,
} = useProviders();
const { chatId, chat, current, background } = useBackgroundWork();
const { usable, picking } = useChatModel(chatId);
const { starting } = useDraftPromotion(() =>
  activeTab.value?.kind === "draft" ? activeTab.value.id : undefined,
);
const { busy: projectBusy } = useProject(
  () => chatId.value ?? `new:${activeTab.value?.id}`,
);
const open = ref(false);
const hasReviews = computed(() => background.value.some((task) => task.review));
const messageCount = computed(() => chat.value?.messages.value.length ?? 0);
const usage = computed(() => chat.value?.usage.value);
const fraction = computed(() => {
  const u = usage.value;
  return u?.limit && u.input != null ? Math.min(1, u.input / u.limit) : null;
});
const number = new Intl.NumberFormat(undefined);
function idle(label: string) {
  return { label, dot: "bg-current opacity-50" };
}
function working(label: string) {
  return { label, dot: "pippo-pulse bg-primary" };
}
function failed(label: string) {
  return { label, dot: "bg-error" };
}
const status = computed(() => {
  if (current.value === "Review needed")
    return { label: current.value, dot: "bg-warning" };
  if (current.value) return working(current.value);
  const tab = activeTab.value;
  if (!tab) return working("Loading…");
  if (tab.kind === "library" || tab.kind === "book") {
    if (booksError.value) return failed("Could not load library");
    if (loadingBooks.value) return working("Loading library…");
    if (tab.kind === "book") return idle("Reading");
    return idle(
      `${books.value.length} ${books.value.length === 1 ? "book" : "books"}`,
    );
  }
  if (starting.value) return working("Connecting…");
  const session = chat.value;
  if (session?.loadError.value) return failed("Could not load chat");
  if (tab.kind === "chat" && !session?.loaded.value)
    return working("Loading chat…");
  if (session?.error.value) return failed("Could not finish");
  if (session?.unsaved.value) return failed("Message not saved");
  if (projectBusy.value) return working("Updating folder…");
  if (picking.value) return working("Changing model…");
  if (chatsError.value) return failed("Could not load chats");
  if (providersError.value) return failed("Could not load providers");
  if (!providersLoaded.value || loadingProviders.value || !chatsLoaded.value)
    return working("Loading…");
  if (!usable.value)
    return idle(
      providers.value.length ? "No model selected" : "No provider connected",
    );
  return idle("Ready");
});
</script>
<template>
  <footer
    class="fixed inset-x-0 bottom-0 flex h-8 items-center gap-3 border-t border-muted bg-muted px-3 text-xs text-muted select-none tabular-nums md:px-4"
  >
    <div role="status" class="flex min-w-0 items-center gap-2">
      <span
        aria-hidden="true"
        class="size-1.5 shrink-0 rounded-full"
        :class="status.dot"
      />
      <span class="truncate-label">{{ status.label }}</span>
    </div>
    <UPopover
      v-if="background.length || open"
      v-model:open="open"
      :content="{ side: 'top', align: 'start' }"
    >
      <UButton
        color="neutral"
        variant="ghost"
        size="xs"
        trailing-icon="i-lucide-chevron-up"
        class="shrink-0 text-muted"
        :aria-label="hasReviews ? `${background.length} in background, review needed` : `${background.length} in background`"
      >
        <UIcon
          v-if="hasReviews"
          name="i-lucide-file-clock"
          class="size-3.5 text-warning"
        />
        {{ background.length }}
        in background
      </UButton>
      <template #content>
        <div class="anchored-menu flex w-80 flex-col p-1">
          <div class="flex shrink-0 items-center justify-between pl-2">
            <h2 class="text-xs font-medium text-muted">Background work</h2>
            <UButton
              color="neutral"
              variant="ghost"
              size="xs"
              icon="i-lucide-x"
              aria-label="Close background work"
              @click="open = false"
            />
          </div>
          <ul v-if="background.length" class="min-h-0 overflow-y-auto">
            <li v-for="task in background" :key="task.id">
              <UButton
                color="neutral"
                variant="ghost"
                class="w-full justify-start gap-2 text-left"
                :title="task.label"
                :aria-label="`${task.label} · ${task.status}`"
                @click="open = false; task.open()"
              >
                <UIcon
                  :name="task.icon"
                  aria-hidden="true"
                  class="size-4 shrink-0"
                  :class="task.review ? 'text-warning' : 'text-muted'"
                />
                <span class="truncate-label">{{ task.label }}</span>
                <span
                  class="ml-auto shrink-0 text-xs"
                  :class="task.review ? 'font-medium text-default' : 'text-muted'"
                >
                  {{ task.status }}
                </span>
              </UButton>
            </li>
          </ul>
          <p v-else role="status" class="p-2 text-sm text-muted">
            All work finished
          </p>
        </div>
      </template>
    </UPopover>
    <div class="ml-auto flex shrink-0 items-center gap-4">
      <span v-if="messageCount" :class="usage&&'hidden md:inline'"
        >{{ messageCount }} {{ messageCount===1?'message':'messages' }}</span
      >
      <UTooltip
        v-if="usage && (usage.input!=null||usage.output!=null)"
        text="Latest model request · input includes context, output includes reasoning"
      >
        <span class="inline-flex items-center gap-2">
          <span class="sr-only">Latest model request:</span>
          <span
            v-if="usage.input!=null"
            class="inline-flex items-center gap-1.5"
          >
            <svg
              v-if="fraction!==null"
              class="size-3.5 -rotate-90"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              stroke-width="2.5"
              aria-hidden="true"
            >
              <circle cx="8" cy="8" r="6" opacity="0.2" />
              <circle
                cx="8"
                cy="8"
                r="6"
                pathLength="1"
                :stroke-dasharray="`${fraction} 1`"
                :class="fraction>=0.9?'text-warning':'text-primary'"
              />
            </svg>
            <span
              >{{ fraction!==null?'Context':'Input' }}
              {{ number.format(usage.input)
              }}<template v-if="fraction!==null && usage.limit">
                / {{ number.format(usage.limit) }}</template
              ></span
            >
          </span>
          <span
            v-if="usage.input!=null && usage.output!=null"
            class="text-dimmed"
            aria-hidden="true"
            >·</span
          >
          <span v-if="usage.output!=null"
            >Output {{ number.format(usage.output) }}</span
          >
          <span class="text-dimmed">tokens</span>
        </span>
      </UTooltip>
    </div>
  </footer>
</template>
