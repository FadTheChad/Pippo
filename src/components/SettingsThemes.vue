<script setup lang="ts">
import { themes, useAppearance } from "../composables/useAppearance";

const { theme } = useAppearance();
</script>

<template>
  <div class="space-y-8">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <h2 class="text-sm font-medium text-highlighted">Color mode</h2>
      <UColorModeSelect aria-label="Appearance" class="w-36" />
    </div>
    <URadioGroup
      v-model="theme"
      :items="themes"
      aria-label="Theme"
      variant="card"
      indicator="hidden"
      :ui="{ fieldset: 'grid grid-cols-1 gap-4 sm:grid-cols-2', item: 'p-2', wrapper: 'items-stretch text-left', label: 'w-full', description: 'px-2 pb-2 text-xs' }"
    >
      <template #label="{ item }">
        <span class="theme-preview" aria-hidden="true" :data-theme="item.value">
          <span class="preview-sidebar"><i /><i /><i /></span>
          <span class="preview-chat">
            <span class="preview-message" />
            <span class="preview-line" /><span class="preview-line short" />
            <span class="preview-prompt"><i /></span>
          </span>
        </span>
        <span class="flex items-center justify-between px-2 pt-3 pb-1">
          {{ item.label }}
          <UIcon
            v-if="theme === item.value"
            name="i-lucide-check"
            class="pippo-rise size-4 text-primary"
          />
        </span>
      </template>
    </URadioGroup>
  </div>
</template>

<style scoped>
.theme-preview {
  display: flex;
  height: 112px;
  overflow: hidden;
  border-radius: var(--radius-sm);
  background: var(--surface-canvas);
  color: var(--surface-accent);
}
.preview-sidebar {
  display: flex;
  flex-direction: column;
  gap: 7px;
  width: 26%;
  padding: 16px 8px;
  background: var(--surface-sidebar);
}
.preview-sidebar i {
  height: 3px;
  background: currentColor;
  opacity: 0.2;
}
.preview-sidebar i:first-child {
  width: 65%;
  opacity: 0.6;
  margin-bottom: 8px;
}
.preview-chat {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: flex-start;
  padding: 16px 12px 10px;
}
.preview-message {
  width: 40%;
  height: 12px;
  align-self: flex-end;
  background: var(--surface-sidebar);
  border-radius: var(--radius-sm);
  margin-bottom: 12px;
}
.preview-line {
  width: 85%;
  height: 3px;
  background: currentColor;
  opacity: 0.3;
  margin-bottom: 5px;
}
.preview-line.short {
  width: 55%;
}
.preview-prompt {
  display: flex;
  justify-content: flex-end;
  width: 100%;
  margin-top: auto;
  padding: 5px;
  border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
  border-radius: var(--radius-md);
}
.preview-prompt i {
  width: 8px;
  height: 8px;
  border-radius: var(--radius-sm);
  background: currentColor;
}
</style>
