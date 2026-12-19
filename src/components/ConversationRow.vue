<script setup lang="ts">
import { computed, ref } from "vue";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversationMenu } from "../composables/useConversationMenu";
import {
  type ConversationDto,
  useConversations,
} from "../composables/useConversations";
import { useProject } from "../composables/useProject";
import InlineRename from "./InlineRename.vue";

const props = defineProps<{ conversation: ConversationDto; active: boolean }>();

const { select, rename } = useConversations();
const { items } = useConversationMenu();
const { isStreaming } = useChatSessions();

const editing = ref(false);
const streaming = computed(() => isStreaming(props.conversation.id));
const { reviews } = useProject(() => props.conversation.id);

function open(event: MouseEvent) {
  const newTab = event.button === 1 || event.ctrlKey || event.metaKey;
  void select(props.conversation.id, { newTab });
}
const menu = computed(() =>
  items(props.conversation, () => {
    editing.value = true;
  }),
);

async function commit(value: string) {
  editing.value = false;
  await rename(props.conversation.id, value);
}
</script>

<template>
  <InlineRename
    v-if="editing"
    class="px-1 py-0.5"
    :model-value="conversation.title"
    @commit="commit"
    @cancel="editing = false"
  />
  <UContextMenu v-else :items="menu">
    <div class="group relative">
      <button
        type="button"
        class="flex w-full min-w-0 items-center gap-2 rounded-md py-1.5 pr-8 pl-2 text-left text-sm transition-colors"
        :class="
          active
            ? 'bg-elevated text-highlighted'
            : 'text-default hover:bg-elevated/60'
        "
        :aria-current="active ? 'page' : undefined"
        @click="open"
        @auxclick.prevent="$event.button === 1 && open($event)"
        @mousedown.middle.prevent
        @dblclick="editing = true"
      >
        <UIcon
          v-if="conversation.pinned"
          name="i-lucide-pin"
          class="size-3.5 shrink-0 text-primary"
        />
        <span class="min-w-0 flex-1 truncate">{{
          conversation.title || "Untitled"
        }}</span>
        <span
          v-if="reviews.length"
          class="shrink-0 text-xs font-medium text-primary"
          >Review</span
        >
        <span
          v-else-if="streaming"
          class="pippo-pulse size-1.5 shrink-0 rounded-full bg-primary"
          role="status"
          aria-label="Replying"
        />
      </button>
      <UDropdownMenu :items="menu" :content="{ align: 'start' }">
        <UButton
          color="neutral"
          variant="ghost"
          size="xs"
          icon="i-lucide-ellipsis"
          aria-label="Chat actions"
          class="absolute top-1/2 right-1 -translate-y-1/2 transition-opacity [@media(hover:hover)]:opacity-0 [@media(hover:hover)]:group-focus-within:opacity-100 [@media(hover:hover)]:group-hover:opacity-100 [@media(hover:hover)]:data-[state=open]:opacity-100"
        />
      </UDropdownMenu>
    </div>
  </UContextMenu>
</template>
