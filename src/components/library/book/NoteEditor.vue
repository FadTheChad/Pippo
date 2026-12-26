<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  ref,
  useTemplateRef,
  watch,
} from "vue";
import { sourceReason, textOffset } from "./noteMarkdown";

const RichNoteEditor = defineAsyncComponent(
  () => import("./RichNoteEditor.vue"),
);
const markdown = defineModel<string>({ required: true });
const markdownField = useTemplateRef<{ textareaRef?: HTMLTextAreaElement }>(
  "markdownField",
);
const rich = useTemplateRef<{ focus: () => void }>("rich");
const offset = ref<number>();
function focus() {
  if (source.value)
    markdownField.value?.textareaRef?.focus({ preventScroll: true });
  else rich.value?.focus();
}
function switchToRich() {
  offset.value = markdownField.value?.textareaRef?.selectionStart;
  source.value = false;
}
const pendingPaste = ref<string>();
function switchToSource(position?: number, paste?: string) {
  offset.value = position;
  pendingPaste.value = paste;
  source.value = true;
}
function insertPaste() {
  const textarea = markdownField.value?.textareaRef;
  if (!textarea || !pendingPaste.value) return;
  const start = textarea.selectionStart;
  const end = textarea.selectionEnd;
  const text = pendingPaste.value;
  const candidate =
    markdown.value.slice(0, start) + text + markdown.value.slice(end);
  textarea.setRangeText(text, start, end, "end");
  markdown.value = candidate;
  pendingPaste.value = undefined;
  focus();
}
watch(
  markdownField,
  (field) => {
    const textarea = field?.textareaRef;
    if (!textarea) return;
    if (offset.value !== undefined) {
      const pos = textOffset(markdown.value, offset.value);
      textarea.setSelectionRange(pos, pos);
    }
    textarea.focus({ preventScroll: true });
    if (offset.value !== undefined && textarea.value.length) {
      textarea.scrollTop =
        (textarea.scrollHeight * textarea.selectionStart) /
          textarea.value.length -
        textarea.clientHeight / 2;
    }
  },
  { flush: "post" },
);
defineExpose({ focus });
const source = ref(!!sourceReason(markdown.value));
const mismatch = ref(false);
const reason = computed(() =>
  mismatch.value
    ? "Using Markdown to preserve formatting."
    : sourceReason(markdown.value),
);
</script>

<template>
  <div v-if="source" class="flex h-full min-h-0 flex-col gap-2">
    <div class="flex shrink-0 items-center justify-between gap-2">
      <span class="text-xs text-muted">{{
        pendingPaste ? 'Choose where to paste.' : reason || 'Markdown'
      }}</span>
      <UButton
        v-if="pendingPaste"
        label="Paste in Markdown"
        size="xs"
        variant="soft"
        @click="insertPaste"
      />
      <UButton
        v-else
        label="Rich text"
        size="xs"
        color="neutral"
        variant="ghost"
        icon="i-lucide-text"
        :disabled="!!reason"
        @click="switchToRich"
      />
    </div>
    <UTextarea
      ref="markdownField"
      v-model="markdown"
      aria-label="Note Markdown"
      placeholder="Write your notes…"
      :rows="2"
      class="min-h-0 w-full flex-1"
      :ui="{ base: 'h-full resize-none font-mono text-sm/6' }"
      @update:model-value="mismatch = false; pendingPaste = undefined"
    />
  </div>
  <RichNoteEditor
    v-else
    v-model="markdown"
    ref="rich"
    :offset="offset"
    @source="switchToSource"
    @mismatch="mismatch = true; source = true"
  />
</template>
