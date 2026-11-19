import { ref } from "vue";
import { useShell } from "./useShell";

const settingsOpen = ref(false);
const settingsSection = ref("themes");

function openSettings() {
  const { paletteOpen } = useShell();
  paletteOpen.value = false;
  settingsSection.value = "themes";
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
    openSettings,
    openProviderSettings,
  };
}
