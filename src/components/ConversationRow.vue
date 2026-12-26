<script setup lang="ts">
import { computed, ref, useTemplateRef } from "vue";
import type { ConversationSearchHitDto_Serialize as SearchHit } from "../bindings";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversationMenu } from "../composables/useConversationMenu";
import {
  type ConversationDto,
  useConversations,
} from "../composables/useConversations";
import { useProject } from "../composables/useProject";
import InlineRename from "./InlineRename.vue";

const props = defineProps<{
  conversation: ConversationDto;
  active: boolean;
  hit?: SearchHit;
  pattern?: RegExp;
}>();

const { select, rename } = useConversations();
const { items } = useConversationMenu();
const { isStreaming } = useChatSessions();

const editing = ref(false);
const label = useTemplateRef<HTMLElement>("label");
const showTitle = ref(false);
function onTooltip(open: boolean) {
  const el = label.value;
  showTitle.value = open && !!el && el.scrollWidth > el.clientWidth;
}

const matchContext = computed(() => {
  if (!props.hit || !props.pattern) return;
  const text = props.hit.excerpt || props.conversation.title;
  const match = props.pattern.exec(text);
  if (!match) return;
  return {
    before: text.slice(0, match.index),
    match: match[0],
    after: text.slice(match.index + match[0].length),
  };
});
const streaming = computed(() => isStreaming(props.conversation.id));
const { reviews } = useProject(() => props.conversation.id);

function open(event: MouseEvent) {
  const newTab = event.button === 1 || event.ctrlKey || event.metaKey;
  void select(props.conversation.id, {
    newTab,
    messageId: props.hit?.messageId,
  });
}
const menu = computed(() =>
  items(
    props.conversation,
    () => {
      editing.value = true;
    },
    props.hit?.messageId,
  ),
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
    <div class="group relative min-w-0">
      <UTooltip
        :text="conversation.title || 'Untitled'"
        :open="showTitle"
        :ui="{ content: 'h-auto max-w-sm', text: 'whitespace-normal wrap-anywhere' }"
        @update:open="onTooltip"
      >
        <button
          type="button"
          class="flex w-full min-w-0 items-center gap-2 rounded-md py-1.5 pr-9 pl-2 text-left text-sm transition-colors"
          :class="
          active
            ? 'bg-selected font-medium text-highlighted'
            : 'text-default group-hover:bg-hover group-focus-within:bg-hover'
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
          <span class="min-w-0 flex-1">
            <span ref="label" class="truncate-label block">
              <template v-if="matchContext && !hit?.excerpt"
                >{{ matchContext.before
                }}<mark class="bg-transparent font-semibold text-primary">{{
                  matchContext.match
                }}</mark>{{ matchContext.after }}</template
              >
              <template v-else>{{ conversation.title || "Untitled" }}</template>
            </span>
            <span
              v-if="hit?.excerpt"
              class="mt-0.5 line-clamp-2 text-xs font-normal wrap-anywhere text-muted"
            >
              <template v-if="matchContext"
                >{{ matchContext.before
                }}<mark class="bg-transparent font-semibold text-primary">{{
                  matchContext.match
                }}</mark>{{ matchContext.after }}</template
              >
              <template v-else>{{ hit.excerpt }}</template>
            </span>
          </span>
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
      </UTooltip>
      <UDropdownMenu :items="menu" :content="{ align: 'start' }">
        <UButton
          color="neutral"
          variant="ghost"
          size="xs"
          icon="i-lucide-ellipsis"
          aria-label="Chat actions"
          class="compact-action absolute top-1/2 right-1 -translate-y-1/2 transition-opacity [@media(hover:hover)]:opacity-0 [@media(hover:hover)]:group-focus-within:opacity-100 [@media(hover:hover)]:group-hover:opacity-100 [@media(hover:hover)]:data-[state=open]:opacity-100"
        />
      </UDropdownMenu>
    </div>
  </UContextMenu>
</template>
