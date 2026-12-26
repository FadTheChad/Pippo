<script setup lang="ts">
import { useIMEGuard } from "@nuxt/ui/composables/useIMEGuard";
import { onMounted, ref, useTemplateRef, watch } from "vue";

const props = defineProps<{ text: string; disabled?: boolean }>();
const draft = ref(props.text);
const emit = defineEmits<{
  save: [value: string];
  cancel: [];
  change: [value: string];
}>();
const field = useTemplateRef<{ textareaRef: HTMLTextAreaElement | null }>(
  "field",
);
function focus() {
  const textarea = field.value?.textareaRef;
  textarea?.focus();
  textarea?.closest("article")?.scrollIntoView({ block: "nearest" });
}
onMounted(focus);
watch(draft, (value) => emit("change", value), { flush: "sync" });
defineExpose({ focus });
function save() {
  if (!props.disabled && draft.value.trim()) emit("save", draft.value.trim());
}
const { onKeydown, onCompositionEnd } = useIMEGuard((event) => {
  if (event.key === "Escape") emit("cancel");
  else save();
});
function onKey(e: KeyboardEvent) {
  if (e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Escape" || e.key === "Enter") {
    e.stopPropagation();
    onKeydown(e);
  }
}
</script>
<template>
  <div class="flex w-[28rem] max-w-full flex-col gap-2">
    <UTextarea
      ref="field"
      v-model="draft"
      @compositionend="onCompositionEnd"
      autoresize
      :rows="2"
      :maxrows="6"
      variant="none"
      class="w-full"
      aria-label="Edit message"
      @keydown="onKey"
    />
    <div class="flex justify-end gap-2">
      <UButton
        label="Cancel edit"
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
