import { computed, ref } from "vue";
import { type AiSettings_Serialize, commands } from "../bindings";
import { errorText } from "../transport";
import { useShell } from "./useShell";

const settings = ref<AiSettings_Serialize | null>(null);
const loaded = ref(false);
const settingsOpen = ref(false);
const settingsSection = ref("themes");

async function refresh() {
  try {
    const r = await commands.getAiSettings();
    if (r.status === "error") throw r.error;
    settings.value = r.data;
    loaded.value = true;
    return true;
  } catch (error) {
    useToast().add({
      title: "Could not load settings",
      description: errorText(error),
      color: "error",
    });
    return false;
  }
}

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
    settings,
    loaded,
    settingsOpen,
    settingsSection,
    configured: computed(() => !!settings.value),
    modelLabel: computed(() => settings.value?.model ?? ""),
    refresh,
    openSettings,
    openProviderSettings,
  };
}
