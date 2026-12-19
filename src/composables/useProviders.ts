import { ref } from "vue";
import {
  commands,
  type ProviderDto_Serialize as ProviderDto,
  type SaveProvider_Deserialize as SaveProvider,
} from "../bindings";
import { notifyError } from "../lib/notify";
import { defaultModel } from "./modelState";
import { useModels } from "./useModels";

const providers = ref<ProviderDto[]>([]);
const loaded = ref(false);
const loadError = ref(false);
let revision = 0;

async function load() {
  loadError.value = false;
  const current = ++revision;
  const r = await commands.listProviders();
  if (current !== revision) return false;
  if (r.status === "error") {
    loadError.value = true;
    notifyError("Could not load providers", r.error);
    return false;
  }
  providers.value = r.data;
  loaded.value = true;
  return true;
}

async function save(input: SaveProvider): Promise<ProviderDto | null> {
  const r = await commands.saveProvider(input);
  if (r.status === "error") {
    notifyError("Could not save provider", r.error);
    return null;
  }
  revision++;
  if (!loaded.value) void load();
  const saved = r.data;
  const exists = providers.value.some((p) => p.id === saved.id);
  providers.value = exists
    ? providers.value.map((p) => (p.id === saved.id ? saved : p))
    : [...providers.value, saved];
  useModels().invalidate(saved.id);
  return saved;
}

async function remove(id: string) {
  const r = await commands.deleteProvider(id);
  if (r.status === "error") {
    notifyError("Could not delete provider", r.error);
    return false;
  }
  revision++;
  providers.value = providers.value.filter((p) => p.id !== id);
  if (defaultModel.value?.providerId === id) defaultModel.value = null;
  useModels().invalidate(id);
  return true;
}

export function useProviders() {
  return { providers, loaded, loadError, load, save, remove };
}
