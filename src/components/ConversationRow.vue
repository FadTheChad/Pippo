<script setup lang="ts">
import { computed, ref } from "vue";
import { useConversationMenu } from "../composables/useConversationMenu";
import {
  type ConversationDto,
  useConversations,
} from "../composables/useConversations";
import InlineRename from "./InlineRename.vue";

const props = defineProps<{ conversation: ConversationDto; active: boolean }>();

const { select, rename } = useConversations();
const { items } = useConversationMenu();

const editing = ref(false);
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
        @click="select(conversation.id)"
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
