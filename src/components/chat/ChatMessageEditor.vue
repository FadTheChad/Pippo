<script setup lang="ts">
import { onMounted, ref, useTemplateRef } from "vue";

const props = defineProps<{ text: string; disabled?: boolean }>();
const draft = ref(props.text);
const emit = defineEmits<{ save: [value: string]; cancel: [] }>();
const field = useTemplateRef<{ textareaRef: HTMLTextAreaElement | null }>(
  "field",
);
onMounted(() => field.value?.textareaRef?.focus());
function save() {
  if (!props.disabled && draft.value.trim()) emit("save", draft.value.trim());
}
function onKey(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.key === "Escape") emit("cancel");
  else if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    save();
  }
}
</script>
<template>
  <div class="flex w-[28rem] max-w-full flex-col gap-2">
    <UTextarea
      ref="field"
      v-model="draft"
      autoresize
      :rows="2"
      :maxrows="10"
      variant="none"
      class="w-full"
      aria-label="Edit message"
      @keydown="onKey"
    />
    <div class="flex justify-end gap-2">
      <UButton
        label="Cancel"
        color="neutral"
        variant="ghost"
        size="xs"
        @click="emit('cancel')"
      /><UButton
        label="Save & resend"
        size="xs"
        :disabled="disabled || !draft.trim()"
        @click="save"
      />
    </div>
  </div>
</template>
