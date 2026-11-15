<script setup lang="ts">
import { nextTick, ref } from "vue";
import { useConversations } from "../composables/useConversations";

defineEmits<{ "toggle-sidebar": [] }>();

const { activeConversation, rename, exportMarkdown } = useConversations();
const editing = ref(false);
const title = ref("");

function start() {
  if (!activeConversation.value) return;
  title.value = activeConversation.value.title;
  editing.value = true;
  nextTick(() =>
    document
      .querySelector<HTMLInputElement>("[data-title-input] input")
      ?.focus(),
  );
}

async function commit() {
  if (!editing.value) return;
  editing.value = false;
  const c = activeConversation.value;
  if (c) await rename(c.id, title.value);
}
</script>

<template>
  <header
    class="app-drag flex h-14 shrink-0 items-center gap-2 border-b border-default px-3"
  >
    <UButton
      class="app-no-drag"
      icon="i-lucide-panel-left"
      color="neutral"
      variant="ghost"
      aria-label="Toggle sidebar"
      @click="$emit('toggle-sidebar')"
    />
    <div class="min-w-0 flex-1">
      <div v-if="editing" data-title-input class="app-no-drag max-w-sm">
        <UInput
          v-model="title"
          size="sm"
          class="w-full"
          @keydown.enter.prevent="commit"
          @keydown.esc.prevent="editing = false"
          @blur="commit"
        />
      </div>
      <button
        v-else
        type="button"
        class="app-no-drag max-w-full truncate rounded-md px-2 py-1 text-sm font-medium text-highlighted hover:bg-elevated"
        title="Click to rename"
        @click="start"
      >
        {{ activeConversation?.title || "New chat" }}
      </button>
    </div>
    <UButton
      v-if="activeConversation"
      class="app-no-drag"
      icon="i-lucide-download"
      color="neutral"
      variant="ghost"
      aria-label="Export as Markdown"
      @click="exportMarkdown(activeConversation.id)"
    />
  </header>
</template>
