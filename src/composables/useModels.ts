import { markRaw, reactive } from "vue";
import { commands, type ModelInfo_Serialize as ModelInfo } from "../bindings";
import type { ModelListState } from "../lib/models";
import { errorText } from "../transport";

const lists = reactive<Record<string, ModelListState>>({});
const inflight = new Map<string, Promise<ModelInfo[] | null>>();
// Bumped on invalidate so responses for a replaced connection are dropped.
const versions = new Map<string, number>();

/** Lazily lists a provider's models; concurrent calls share one request. */
function listModels(
  providerId: string,
  refresh = false,
): Promise<ModelInfo[] | null> {
  const pending = inflight.get(providerId);
  if (pending) return pending;
  lists[providerId] ??= {
    models: [],
    loading: false,
    loaded: false,
    error: "",
  };
  const cached = lists[providerId];

  const version = versions.get(providerId) ?? 0;
  cached.loading = true;
  cached.error = "";
  const request = (async () => {
    let models: ModelInfo[] | null = null;
    let error = "";
    try {
      const r = await commands.listModels(providerId, refresh);
      if (r.status === "error") throw r.error;
      models = r.data;
    } catch (e) {
      error = errorText(e) || "The provider did not respond.";
    }
    const state = lists[providerId];
    if (state && (versions.get(providerId) ?? 0) === version) {
      state.loading = false;
      state.error = error;
      if (models) {
        // Catalogs are replaced as a whole. Avoid proxying every model during search.
        state.models = markRaw(models);
        state.loaded = true;
      }
    }
    return models;
  })();
  inflight.set(providerId, request);
  void request.finally(() => {
    if (inflight.get(providerId) === request) inflight.delete(providerId);
  });
  return request;
}

/** Forget a provider's models, e.g. after its connection changed. */
function invalidate(providerId: string) {
  versions.set(providerId, (versions.get(providerId) ?? 0) + 1);
  inflight.delete(providerId);
  delete lists[providerId];
}

export function useModels() {
  return { lists, listModels, invalidate };
}
