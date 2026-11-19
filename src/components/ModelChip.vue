<script setup lang="ts">
import { useSettings } from "../composables/useSettings";

const {
  configured,
  modelLabel,
  openProviderSettings: openSettings,
} = useSettings();
</script>

<template>
  <UTooltip :text="modelLabel" :disabled="!configured">
    <UButton
      v-if="configured"
      color="neutral"
      variant="ghost"
      size="xs"
      icon="i-lucide-cpu"
      :label="modelLabel"
      :aria-label="`Model: ${modelLabel}. Open settings`"
      class="max-w-56"
      :ui="{ label: 'truncate' }"
      @click="openSettings"
    />
    <UButton
      v-else
      color="warning"
      variant="soft"
      size="xs"
      icon="i-lucide-plug-zap"
      label="Connect a provider"
      @click="openSettings"
    />
  </UTooltip>
</template>
