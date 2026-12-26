<script setup lang="ts">
import { useSettings } from "../composables/useSettings";
import ModelPicker from "./ModelPicker.vue";

const { restoreTabs } = useSettings();
</script>

<template>
  <div class="divide-y divide-default">
    <USwitch
      v-model="restoreTabs"
      label="Reopen tabs on launch"
      description="Unsent drafts aren’t restored."
      class="flex-row-reverse items-center justify-between gap-4 pb-5"
      :ui="{ wrapper: 'ms-0 space-y-1', label: 'text-highlighted', description: 'text-xs leading-5 text-muted' }"
    />
    <div class="flex items-center justify-between gap-4 pt-5">
      <div class="min-w-36 space-y-1">
        <p class="text-sm font-medium text-highlighted">Default model</p>
        <p class="text-xs leading-5 text-muted">
          Switching models in a chat also updates this default.
        </p>
      </div>
      <div class="flex min-w-0 shrink-0 max-w-[55%] justify-end">
        <ModelPicker size="md" />
      </div>
    </div>
  </div>
</template>
