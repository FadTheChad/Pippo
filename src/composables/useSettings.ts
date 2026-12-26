import { useLocalStorage } from "@vueuse/core";
import { ref } from "vue";
import { useShell } from "./useShell";

const settingsOpen = ref(false);
const settingsSection = ref("general");
const restoreTabs = useLocalStorage("pippo:restore-tabs", false);

function openSettings() {
  const { paletteOpen, sidebarOpen } = useShell();
  paletteOpen.value = false;
  sidebarOpen.value = false;
  settingsSection.value = "general";
  settingsOpen.value = true;
}

function openProviderSettings() {
  openSettings();
  settingsSection.value = "providers";
}

export function useSettings() {
  return {
    settingsOpen,
    settingsSection,
    restoreTabs,
    openSettings,
    openProviderSettings,
  };
}
