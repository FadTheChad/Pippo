<script setup lang="ts">
import { preventImeDismiss, useDialogFocus } from "../composables/useShell";

const open = defineModel<boolean>("open", { required: true });
defineProps<{ title: string; description: string; confirmLabel?: string }>();
defineEmits<{ confirm: [] }>();
const restoreFocus = useDialogFocus(() => open.value);
</script>

<template>
  <UModal
    v-model:open="open"
    :title="title"
    :description="description"
    :close="false"
    :content="{
      onCloseAutoFocus: restoreFocus,
      onEscapeKeyDown: preventImeDismiss,
    }"
    :ui="{
      wrapper: 'min-w-0',
      header: 'min-h-0 overflow-y-auto',
      description: 'mt-2 leading-6 wrap-anywhere',
      footer: 'shrink-0 justify-end gap-2',
    }"
  >
    <template #footer>
      <UButton
        color="neutral"
        variant="outline"
        class="min-h-9"
        @click="open = false"
      >
        Cancel
      </UButton>
      <UButton color="error" class="min-h-9" @click="$emit('confirm')">
        {{ confirmLabel ?? 'Delete' }}
      </UButton>
    </template>
  </UModal>
</template>
