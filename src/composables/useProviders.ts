import { ref } from "vue";
import {
  commands,
  type ProviderDto_Serialize as ProviderDto,
  type SaveProvider_Deserialize as SaveProvider,
} from "../bindings";
import { errorText } from "../transport";
import { defaultModel } from "./modelState";
import { useModels } from "./useModels";

const providers = ref<ProviderDto[]>([]);
const loaded = ref(false);
const loading = ref(false);
const loadError = ref("");
let revision = 0;

async function load() {
  loading.value = true;
  loadError.value = "";
  const current = ++revision;
  try {
    const r = await commands.listProviders();
    if (current !== revision) return false;
    if (r.status === "error") throw r.error;
    providers.value = r.data;
    loaded.value = true;
    return true;
  } catch (e) {
    if (current === revision) loadError.value = errorText(e) || "Try again.";
    return false;
  } finally {
    if (current === revision) loading.value = false;
  }
}

async function save(input: SaveProvider): Promise<ProviderDto> {
  const r = await commands.saveProvider(input);
  if (r.status === "error") throw r.error;
  revision++;
  loading.value = false;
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
  if (r.status === "error") throw r.error;
  revision++;
  loading.value = false;
  providers.value = providers.value.filter((p) => p.id !== id);
  if (defaultModel.value?.providerId === id) defaultModel.value = null;
  useModels().invalidate(id);
}

export function useProviders() {
  return { providers, loaded, loading, loadError, load, save, remove };
}
