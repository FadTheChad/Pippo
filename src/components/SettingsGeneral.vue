<script setup lang="ts">
import { useSettings } from "../composables/useSettings";

const { restoreTabs } = useSettings();
</script>

<template>
  <div class="divide-y divide-default border-y border-default">
    <USwitch
      v-model="restoreTabs"
      label="Reopen tabs on launch"
      description="Pick up with the chats you had open."
      class="flex-row-reverse justify-between gap-4 py-4"
      :ui="{ wrapper: 'ms-0' }"
    />
  </div>
</template>
