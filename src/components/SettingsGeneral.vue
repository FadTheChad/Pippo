<script setup lang="ts">
import { useSettings } from "../composables/useSettings";
import ModelPicker from "./ModelPicker.vue";

const { restoreTabs } = useSettings();
</script>

<template>
  <div class="divide-y divide-default border-y border-default">
    <USwitch
      v-model="restoreTabs"
      label="Reopen tabs on launch"
      class="flex-row-reverse justify-between gap-4 py-4"
      :ui="{ wrapper: 'ms-0' }"
    />
    <div class="flex items-center justify-between gap-4 py-4">
      <span class="text-sm">Default model</span><ModelPicker />
    </div>
  </div>
</template>
