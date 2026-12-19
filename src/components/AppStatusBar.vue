<script setup lang="ts">
import { computed } from "vue";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversations } from "../composables/useConversations";
import { useLibrary } from "../composables/useLibrary";
import { useNoteJobs } from "../composables/useNoteJobs";
import { useProject } from "../composables/useProject";
import { useTabs } from "../composables/useTabs";

const { activeTab } = useTabs();
const { conversations } = useConversations();
const { isStreaming, peek } = useChatSessions();
const { active: notes } = useNoteJobs();
const { books, importing } = useLibrary();
const chatId = computed(() =>
  activeTab.value?.kind === "chat" ? activeTab.value.conversationId : null,
);
const { reviews } = useProject(() => chatId.value ?? "");
const chat = computed(() => (chatId.value ? peek(chatId.value) : undefined));
const messageCount = computed(() => chat.value?.messages.value.length ?? 0);
const usage = computed(() => chat.value?.usage.value);
const fraction = computed(() => {
  const u = usage.value;
  return u?.limit && u.input != null ? Math.min(1, u.input / u.limit) : null;
});
const number = new Intl.NumberFormat(undefined);
const activeNote = computed(() => {
  const tab = activeTab.value;
  if (tab?.kind === "book")
    return notes.value.find((n) => n.bookId === tab.bookId);
});
const background = computed(
  () =>
    conversations.value.reduce(
      (n, c) => n + Number(c.id !== chatId.value && isStreaming(c.id)),
      0,
    ) +
    notes.value.length -
    Number(!!activeNote.value) +
    importing.value.length,
);
const status = computed(() => {
  if (reviews.value.length) return "Awaiting review";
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
        :class="reviews.length?'bg-warning':chat?.busy.value||activeNote?'pippo-pulse bg-primary':'bg-current opacity-50'"
      />
      <span class="truncate">{{ status }}</span>
    </div>
    <span v-if="background>0" class="shrink-0 text-dimmed"
      >{{ background }}
      in background</span
    >
    <div class="ml-auto flex shrink-0 items-center gap-4">
      <span v-if="activeNote?.progress"
        >Part {{ activeNote.progress.index+1 }} of
        {{ activeNote.progress.total }}</span
      >
      <span v-if="messageCount" :class="usage&&'hidden sm:inline'"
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
