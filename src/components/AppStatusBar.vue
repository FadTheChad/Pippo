<script setup lang="ts">
import { computed, ref } from "vue";
import { useBackgroundWork } from "../composables/useBackgroundWork";
import { useChatSessions } from "../composables/useChatSessions";
import { useLibrary } from "../composables/useLibrary";
import { hasPendingReview } from "../composables/useProject";
import { useTabs } from "../composables/useTabs";

const { activeTab } = useTabs();
const { books } = useLibrary();
const { peek } = useChatSessions();
const { chatId, activeNote, background } = useBackgroundWork();
const open = ref(false);
const hasReviews = computed(() => background.value.some((task) => task.review));
const reviewing = computed(
  () => !!chatId.value && hasPendingReview(chatId.value),
);
const chat = computed(() => (chatId.value ? peek(chatId.value) : undefined));
const messageCount = computed(() => chat.value?.messages.value.length ?? 0);
const usage = computed(() => chat.value?.usage.value);
const fraction = computed(() => {
  const u = usage.value;
  return u?.limit && u.input != null ? Math.min(1, u.input / u.limit) : null;
});
const number = new Intl.NumberFormat(undefined);
const status = computed(() => {
  if (reviewing.value) return "Awaiting review";
  if (chat.value?.busy.value) return "Responding";
  if (activeNote.value)
    return activeNote.value.phase === "thinking" ? "Thinking" : "Making notes";
  if (activeTab.value?.kind === "book") return "Reading";
  if (activeTab.value?.kind === "library")
    return `${books.value.length} ${books.value.length === 1 ? "book" : "books"}`;
  if (chat.value?.loadError.value) return "Could not load chat";
  if (chat.value?.error.value) return "Reply interrupted";
  return "Ready";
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
        :class="reviewing?'bg-warning':chat?.busy.value||activeNote?'pippo-pulse bg-primary':'bg-current opacity-50'"
      />
      <span class="truncate">{{ status }}</span>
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
      >
        <UIcon
          v-if="hasReviews"
          name="i-lucide-file-clock"
          class="size-3.5 text-warning"
        />
        {{ background.length }}
        in background
        <span v-if="hasReviews" class="sr-only"
          >Includes chats awaiting review</span
        >
      </UButton>
      <template #content>
        <div class="w-80 p-1">
          <div class="flex items-center justify-between pl-2">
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
          <ul v-if="background.length" class="max-h-[60vh] overflow-y-auto">
            <li v-for="task in background" :key="task.id">
              <UButton
                color="neutral"
                variant="ghost"
                class="w-full justify-start gap-2 text-left"
                :title="task.label"
                @click="open = false; task.open()"
              >
                <UIcon
                  :name="task.icon"
                  aria-hidden="true"
                  class="size-4 shrink-0"
                  :class="task.review ? 'text-warning' : 'text-muted'"
                />
                <span class="min-w-0 truncate">{{ task.label }}</span>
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
      <span v-if="activeNote?.progress"
        >Part {{ activeNote.progress.index+1 }} of
        {{ activeNote.progress.total }}</span
      >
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
