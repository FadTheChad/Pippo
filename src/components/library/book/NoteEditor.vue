<script setup lang="ts">
import { computed, defineAsyncComponent, ref } from "vue";
import { sourceReason } from "./noteMarkdown";

const RichNoteEditor = defineAsyncComponent(
  () => import("./RichNoteEditor.vue"),
);
const markdown = defineModel<string>({ required: true });
const source = ref(!!sourceReason(markdown.value));
const mismatch = ref(false);
const reason = computed(() =>
  mismatch.value
    ? "Using Markdown to preserve formatting."
    : sourceReason(markdown.value),
);
</script>

<template>
  <div v-if="source" class="flex flex-col gap-2">
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs text-muted">{{ reason || 'Markdown' }}</span>
      <UButton
        label="Rich text"
        size="xs"
        color="neutral"
        variant="ghost"
        icon="i-lucide-text"
        :disabled="!!reason"
        @click="source = false"
      />
    </div>
    <UTextarea
      v-model="markdown"
      aria-label="Note Markdown"
      autoresize
      :rows="16"
      :maxrows="36"
      class="w-full"
      :ui="{ base: 'font-mono text-sm/6' }"
      @update:model-value="mismatch = false"
    />
  </div>
  <RichNoteEditor
    v-else
    v-model="markdown"
    @source="source = true"
    @mismatch="mismatch = true; source = true"
  />
</template>
