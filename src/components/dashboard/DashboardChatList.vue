<script setup lang="ts">
import { useChatSessions } from "../../composables/useChatSessions";
import type { ConversationDto } from "../../composables/useConversations";
import { relativeTime, wantsNewTab } from "./dashboard";

defineProps<{ label: string; items: ConversationDto[]; now: Date }>();
const emit = defineEmits<{ open: [id: string, newTab: boolean] }>();

const { isStreaming } = useChatSessions();

function onClick(e: MouseEvent, id: string) {
  emit("open", id, wantsNewTab(e));
}

function onAuxClick(e: MouseEvent, id: string) {
  if (e.button !== 1) return;
  e.preventDefault();
  emit("open", id, true);
}
</script>

<template>
  <section class="flex min-w-0 flex-col gap-1">
    <h2 class="px-2 text-xs font-medium text-dimmed">{{ label }}</h2>
    <ul class="flex flex-col">
      <li v-for="c in items" :key="c.id">
        <button
          type="button"
          class="group flex w-full min-w-0 items-baseline gap-3 rounded-md px-2 py-1.5 text-left text-sm text-default transition-colors hover:bg-elevated/60 hover:text-highlighted focus-visible:outline-2 focus-visible:outline-primary"
          @click="onClick($event, c.id)"
          @mousedown.middle.prevent
          @auxclick="onAuxClick($event, c.id)"
        >
          <span class="min-w-0 flex-1 truncate">{{
            c.title || "Untitled"
          }}</span>
          <span
            v-if="isStreaming(c.id)"
            class="size-1.5 shrink-0 self-center rounded-full bg-primary motion-safe:animate-pulse"
            role="img"
            aria-label="Replying"
          />
          <time
            v-else
            class="shrink-0 text-xs text-dimmed tabular-nums"
            :datetime="c.updatedAt ? new Date(c.updatedAt).toISOString() : undefined"
          >
            {{ relativeTime(c.updatedAt ?? c.createdAt, now) }}
          </time>
        </button>
      </li>
    </ul>
  </section>
</template>
