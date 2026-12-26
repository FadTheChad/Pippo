<script setup lang="ts">
import { themes, useAppearance } from "../composables/useAppearance";

const { theme } = useAppearance();
</script>

<template>
  <div class="space-y-5 [@media(max-height:600px)]:space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-sm font-medium text-highlighted">Color mode</h2>
      <UColorModeSelect aria-label="Color mode" class="w-36" />
    </div>
    <URadioGroup
      v-model="theme"
      :items="themes"
      legend="Theme"
      variant="card"
      indicator="hidden"
      :ui="{
        legend: 'mb-2 font-medium text-highlighted',
        fieldset: 'grid min-w-0 grid-cols-1 gap-3 min-[440px]:grid-cols-2 min-[700px]:grid-cols-3 [@media(max-height:600px)]:gap-2',
        item: 'min-w-0 items-start p-2 transition-colors hover:bg-hover has-data-[state=checked]:bg-selected has-data-[state=checked]:border-primary has-data-[state=checked]:ring-1 has-data-[state=checked]:ring-primary',
        wrapper: 'min-w-0 items-stretch text-left',
        label: 'w-full',
        description: 'px-1 text-xs leading-4 text-muted',
      }"
    >
      <template #label="{ item }">
        <span class="theme-preview" aria-hidden="true" :data-theme="item.value">
          <span class="preview-sidebar"><i /><i /><i /><i /></span>
          <span class="preview-chat">
            <span class="preview-message" />
            <span class="preview-line" /><span class="preview-line short" />
            <span class="preview-prompt"><i /></span>
          </span>
        </span>
        <span class="flex items-center justify-between px-1 pt-2 font-semibold">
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
  height: clamp(52px, calc(20dvh - 44px), 112px);
  overflow: hidden;
  border-radius: var(--radius-sm);
  background: var(--surface-canvas);
  color: var(--surface-ink);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 10%, transparent);
}
.preview-sidebar {
  display: flex;
  flex-direction: column;
  gap: 5px;
  width: 28%;
  padding: 9px 5px;
  background: var(--surface-sidebar);
}
.preview-sidebar i {
  height: 3px;
  background: currentColor;
  opacity: 0.2;
}
.preview-sidebar i:first-child {
  width: 65%;
  opacity: 0.7;
}
.preview-sidebar i:nth-child(2) {
  height: 7px;
  margin-bottom: 2px;
  border: 1px solid currentColor;
  border-radius: var(--radius-sm);
  background: transparent;
}
.preview-sidebar i:nth-child(3) {
  opacity: 0.65;
  background: var(--surface-accent);
}
.preview-chat {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: flex-start;
  padding: 9px 8px 6px;
}
.preview-message {
  width: 40%;
  height: 14%;
  align-self: flex-end;
  background: var(--surface-raised);
  border-radius: var(--radius-md);
  margin-bottom: 6px;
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
  padding: 3px;
  border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
  border-radius: var(--radius-lg);
}
.preview-prompt i {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-sm);
  background: var(--surface-accent);
}
</style>
