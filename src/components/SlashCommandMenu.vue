<script setup lang="ts">
import { watchPostEffect } from "vue";
import type { CommandId, SlashCommand } from "../lib/commands";

const props = defineProps<{
  items: readonly SlashCommand[];
  active: number;
  listId: string;
}>();
const emit = defineEmits<{ select: [id: CommandId]; hover: [index: number] }>();

watchPostEffect(() => {
  document
    .getElementById(`${props.listId}-${props.active}`)
    ?.scrollIntoView({ block: "nearest" });
});
</script>

<template>
  <div
    :id="listId"
    role="listbox"
    aria-label="Chat commands"
    class="max-h-[min(18.5rem,var(--reka-popover-content-available-height))] overflow-y-auto p-1"
  >
    <button
      v-for="(item, i) in items"
      :id="`${listId}-${i}`"
      :key="item.id"
      type="button"
      tabindex="-1"
      role="option"
      :aria-selected="active === i"
      class="flex h-9 w-full cursor-pointer items-center gap-2 rounded-md px-2 text-sm"
      :class="active === i ? 'bg-selected text-highlighted' : 'hover:bg-hover'"
      @pointerdown.prevent
      @pointermove="emit('hover', i)"
      @click="emit('select', item.id)"
    >
      <UIcon :name="item.icon" class="size-4 shrink-0 text-muted" />
      <span class="shrink-0">{{ item.label }}</span>
      <span class="ml-auto truncate text-xs text-muted">{{
        item.description
      }}</span>
    </button>
  </div>
</template>
