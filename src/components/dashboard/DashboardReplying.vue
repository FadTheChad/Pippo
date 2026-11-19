<script setup lang="ts">
import { computed } from "vue";
import { useChatSessions } from "../../composables/useChatSessions";
import type { ConversationDto } from "../../composables/useConversations";
import type { NoteJob } from "../../composables/useNoteJobs";
import { textOf } from "../../lib/messages";
import { noteProgressText } from "../../lib/notes";
import { replyTail, wantsNewTab } from "./dashboard";

const props = withDefaults(
  defineProps<{
    items: ConversationDto[];
    more: number;
    noteJobs?: NoteJob[];
  }>(),
  { noteJobs: () => [] },
);
const emit = defineEmits<{
  open: [id: string, newTab: boolean];
  openBook: [id: string, newTab: boolean];
}>();

const { isStreaming, session } = useChatSessions();

function tail(id: string) {
  // Guard first: session() would create a session that is not there.
  if (!isStreaming(id)) return "";
  const last = session(id).messages.value.at(-1);
  return last?.role === "assistant" ? replyTail(textOf(last)) : "";
}

const rows = computed(() =>
  props.items.map((c) => ({ ...c, tail: tail(c.id) })),
);

function onClick(e: MouseEvent, id: string) {
  emit("open", id, wantsNewTab(e));
}

function onBookClick(e: MouseEvent, id: string) {
  emit("openBook", id, wantsNewTab(e));
}
</script>

<template>
  <section class="flex min-w-0 flex-col gap-1.5">
    <h2 class="flex items-center gap-2 px-2 text-xs font-medium text-primary">
      <span
        class="pippo-pulse size-1.5 rounded-full bg-primary"
        aria-hidden="true"
      />
      Replying now
      <span v-if="more" class="font-normal text-dimmed">+{{ more }}</span>
    </h2>
    <ul class="flex flex-col">
      <li v-for="job in props.noteJobs" :key="`note-${job.id}`">
        <button
          type="button"
          class="flex w-full min-w-0 flex-col gap-0.5 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-elevated/60"
          @click="onBookClick($event, job.bookId)"
          @mousedown.middle.prevent
          @auxclick="$event.button === 1 && onBookClick($event, job.bookId)"
        >
          <span class="truncate text-sm text-highlighted">{{ job.title }}</span>
          <UChatShimmer
            :text="`Writing notes${job.progress ? ` · ${noteProgressText(job.progress)}` : ''}`"
            class="text-xs"
          />
        </button>
      </li>
      <li v-for="c in rows" :key="c.id">
        <button
          type="button"
          class="flex w-full min-w-0 flex-col gap-0.5 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-elevated/60"
          @click="onClick($event, c.id)"
        >
          <span class="truncate text-sm text-highlighted">{{
            c.title || "Untitled"
          }}</span>
          <!-- RTL box: short text stays left, long text keeps its newest end visible. -->
          <span
            v-if="c.tail"
            dir="rtl"
            class="overflow-hidden text-left text-xs whitespace-nowrap text-muted"
            :class="
              c.tail.length > 60 &&
              '[mask-image:linear-gradient(to_right,transparent,black_2rem)]'
            "
          >
            <span dir="ltr">{{ c.tail }}</span>
          </span>
          <UChatShimmer v-else text="Thinking…" class="text-xs" />
        </button>
      </li>
    </ul>
  </section>
</template>
