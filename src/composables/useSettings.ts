import { computed, ref } from "vue";
import { type AiSettings_Serialize, commands } from "../bindings";

const settings = ref<AiSettings_Serialize | null>(null);
const loaded = ref(false);
const settingsOpen = ref(false);

async function refresh() {
  const r = await commands.getAiSettings();
  if (r.status === "ok") settings.value = r.data;
  loaded.value = true;
}

function openSettings() {
  settingsOpen.value = true;
}

export function useSettings() {
  return {
    settings,
    loaded,
    settingsOpen,
    configured: computed(() => !!settings.value),
    modelLabel: computed(() => settings.value?.model ?? ""),
    refresh,
    openSettings,
  };
}
