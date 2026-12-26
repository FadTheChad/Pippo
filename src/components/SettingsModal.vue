<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import { useSettings } from "../composables/useSettings";
import { preventImeDismiss } from "../composables/useShell";
import SettingsAbout from "./SettingsAbout.vue";
import SettingsGeneral from "./SettingsGeneral.vue";
import SettingsLibrary from "./SettingsLibrary.vue";
import SettingsProviders from "./SettingsProviders.vue";
import SettingsThemes from "./SettingsThemes.vue";

const emit = defineEmits<{ closeAutoFocus: [event: Event] }>();
function focusSection(event: Event) {
  const tab = (event.target as HTMLElement).querySelector<HTMLElement>(
    '[role="tab"][aria-selected="true"]',
  );
  if (!tab) return;
  event.preventDefault();
  tab.focus();
}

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
    :content="{
      onOpenAutoFocus: focusSection,
      onCloseAutoFocus: (event: Event) => emit('closeAutoFocus', event),
      onEscapeKeyDown: preventImeDismiss,
    }"
    :ui="{
      content: 'max-w-4xl h-[min(43rem,calc(100dvh-2rem))] sm:max-h-[calc(100dvh-2rem)]',
      body: 'min-h-0 p-0 sm:p-0 flex overflow-hidden',
      header: 'shrink-0 py-3',
      close: 'top-2.5',
    }"
  >
    <template #body>
      <UTabs
        v-model="section"
        :items="sections"
        :orientation="wide ? 'vertical' : 'horizontal'"
        :unmount-on-hide="false"
        variant="pill"
        class="min-h-0 min-w-0 w-full items-stretch gap-0"
        :ui="{
          list: 'shrink-0 justify-start gap-1 overflow-auto rounded-none border-b border-default bg-muted p-2 sm:w-40 sm:border-r sm:border-b-0 lg:w-44 lg:p-3',
          indicator: 'hidden',
          trigger: 'min-h-9 grow-0 shrink-0 rounded-md px-2.5 py-2 sm:justify-start data-[state=inactive]:hover:bg-hover data-[state=active]:bg-selected data-[state=active]:font-semibold data-[state=active]:text-highlighted',
          leadingIcon: 'hidden size-4 sm:block',
          content: 'min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain p-4 md:p-6',
        }"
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
