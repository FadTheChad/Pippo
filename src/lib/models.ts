import type { CommandPaletteGroup, CommandPaletteItem } from "@nuxt/ui";
import type {
  ModelInfo_Serialize as ModelInfo,
  ModelRef,
  ProviderDto_Serialize as ProviderDto,
} from "../bindings";

export interface ModelListState {
  models: ModelInfo[];
  loading: boolean;
  loaded: boolean;
  error: string;
}

export function sameModel(a?: ModelRef | null, b?: ModelRef | null): boolean {
  return !!a && !!b && a.providerId === b.providerId && a.model === b.model;
}

/** A model that can actually be sent to: a provider plus a non-empty id. */
export function isUsable(model?: ModelRef | null): model is ModelRef {
  return !!model?.model;
}

/**
 * Conversation model if its provider still exists, else the global default,
 * else the first provider with no model chosen yet.
 */
export function resolveModel(
  conversationModel: ModelRef | null | undefined,
  defaultModel: ModelRef | null | undefined,
  providers: readonly ProviderDto[],
): ModelRef | null {
  const exists = (m?: ModelRef | null): m is ModelRef =>
    !!m && providers.some((p) => p.id === m.providerId);
  if (exists(conversationModel)) return conversationModel;
  if (exists(defaultModel)) return defaultModel;
  const first = providers[0];
  return first ? { providerId: first.id, model: "" } : null;
}

export function modelLabel(
  model: ModelRef,
  lists: Readonly<Record<string, ModelListState | undefined>>,
): string {
  const info = lists[model.providerId]?.models.find(
    (m) => m.id === model.model,
  );
  return info?.name || model.model;
}

export interface PickerOptions {
  providers: readonly ProviderDto[];
  lists: Readonly<Record<string, ModelListState | undefined>>;
  current: ModelRef | null;
  onPick: (model: ModelRef) => void;
  onRetry: (providerId: string) => void;
}

/** Keep manual entry independent of catalog construction while searching. */
export function manualModelGroup(
  o: PickerOptions,
  search: string,
): CommandPaletteGroup<CommandPaletteItem> | null {
  const model = search.trim();
  if (!model) return null;
  const items: CommandPaletteItem[] = [];
  for (const p of o.providers) {
    const ref = { providerId: p.id, model };
    if (
      sameModel(o.current, ref) ||
      o.lists[p.id]?.models.some((m) => m.id === model)
    )
      continue;
    items.push({
      label: `Use “${model}”`,
      prefix: o.providers.length > 1 ? p.name : undefined,
      suffix: "Manual ID",
      icon: "i-lucide-keyboard",
      onSelect: (e) => {
        e.preventDefault();
        o.onPick(ref);
      },
    });
  }
  return items.length ? { id: "manual", ignoreFilter: true, items } : null;
}

/** Keep discovery status visible even when the catalog is filtered. */
export function buildPickerGroups(
  o: PickerOptions,
): CommandPaletteGroup<CommandPaletteItem>[] {
  const groups: CommandPaletteGroup<CommandPaletteItem>[] = [];
  const statuses: CommandPaletteGroup<CommandPaletteItem>[] = [];

  const modelItem = (p: ProviderDto, m: ModelInfo): CommandPaletteItem => {
    const ref = { providerId: p.id, model: m.id };
    const active = sameModel(ref, o.current);
    return {
      label: m.name || m.id,
      suffix: m.name && m.name !== m.id ? m.id : undefined,
      // Virtualized palettes flatten their groups, so the provider goes on the row.
      prefix: o.providers.length > 1 ? p.name : undefined,
      active,
      class: active ? "before:bg-selected text-highlighted" : undefined,
      onSelect: (e) => {
        e.preventDefault();
        o.onPick(ref);
      },
    };
  };

  for (const p of o.providers) {
    const id = `provider:${p.id}`;
    const state = o.lists[p.id];
    const current =
      o.current?.providerId === p.id && o.current.model
        ? o.current.model
        : undefined;

    const items = state?.models.map((m) => modelItem(p, m)) ?? [];
    if (current && !state?.models.some((m) => m.id === current)) {
      items.unshift({
        ...modelItem(p, { id: current, name: null }),
        suffix: "Previously selected",
      });
    }
    if (items.length) groups.push({ id, label: p.name, items });

    const cached = !!state?.models.length;
    if (cached && !state?.error && !state?.loading) continue;
    const loading = !state || state.loading;
    const failed = !!state?.error;
    const label = loading
      ? cached
        ? "Refreshing models…"
        : "Loading models…"
      : failed
        ? cached
          ? "Refresh failed · Retry"
          : "Could not load models · Retry"
        : "No models returned · Retry";
    statuses.push({
      id: `status:${p.id}`,
      ignoreFilter: true,
      items: [
        {
          label,
          prefix: o.providers.length > 1 ? p.name : undefined,
          loading,
          disabled: loading,
          icon: "i-lucide-refresh-cw",
          ui: failed
            ? { itemLeadingIcon: cached ? "text-warning" : "text-error" }
            : undefined,
          onSelect: (e) => {
            e.preventDefault();
            o.onRetry(p.id);
          },
        },
      ],
    });
  }
  return [...statuses, ...groups];
}
