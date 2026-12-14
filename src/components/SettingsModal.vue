<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import { useSettings } from "../composables/useSettings";
import SettingsAbout from "./SettingsAbout.vue";
import SettingsGeneral from "./SettingsGeneral.vue";
import SettingsLibrary from "./SettingsLibrary.vue";
import SettingsProviders from "./SettingsProviders.vue";
import SettingsThemes from "./SettingsThemes.vue";

const { settingsOpen, settingsSection: section } = useSettings();
const wide = useMediaQuery("(min-width: 640px)");
const sections = [
  {
    label: "General",
    icon: "i-lucide-sliders-horizontal",
    value: "general",
    slot: "general" as const,
  },
  {
    label: "Appearance",
    icon: "i-lucide-palette",
    value: "themes",
    slot: "themes" as const,
  },
  {
    label: "Providers",
    icon: "i-lucide-plug",
    value: "providers",
    slot: "providers" as const,
  },
  {
    label: "Library",
    icon: "i-lucide-book-open",
    value: "library",
    slot: "library" as const,
  },
  {
    label: "About",
    icon: "i-lucide-info",
    value: "about",
    slot: "about" as const,
  },
];
</script>

<template>
  <UModal
    v-model:open="settingsOpen"
    title="Settings"
    :ui="{ content: 'max-w-4xl h-[min(46rem,calc(100dvh-4rem))]', body: 'min-h-0 p-0 sm:p-0 flex overflow-hidden', header: 'shrink-0' }"
  >
    <template #body>
      <UTabs
        v-model="section"
        :items="sections"
        :orientation="wide ? 'vertical' : 'horizontal'"
        :unmount-on-hide="false"
        variant="pill"
        class="min-h-0 w-full items-stretch gap-0"
        :ui="{ list: 'shrink-0 rounded-none bg-muted p-3 sm:w-44 sm:justify-start border-b sm:border-b-0 sm:border-r border-default', trigger: 'sm:justify-start grow-0 py-2.5', content: 'min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-8' }"
      >
        <template #general><SettingsGeneral /></template>
        <template #themes><SettingsThemes /></template>
        <template #about><SettingsAbout /></template>
        <template #providers><SettingsProviders /></template>
        <template #library><SettingsLibrary /></template>
      </UTabs>
    </template>
  </UModal>
</template>
