import type { CommandPaletteGroup, CommandPaletteItem } from "@nuxt/ui";
import type {
  ModelInfo_Serialize as ModelInfo,
  ModelRef,
  ProviderDto_Serialize as ProviderDto,
} from "../bindings";
import { kindInfo } from "./providers";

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
  search: string;
  onPick: (model: ModelRef) => void;
  onRetry: (providerId: string) => void;
  onRefresh: () => void;
  onManage: () => void;
}

function matches(text: string, search: string) {
  return text.toLowerCase().includes(search.toLowerCase());
}

/** Groups for UCommandPalette: one per provider connection, then actions. */
export function buildPickerGroups(
  o: PickerOptions,
): CommandPaletteGroup<CommandPaletteItem>[] {
  const search = o.search.trim();
  const groups: CommandPaletteGroup<CommandPaletteItem>[] = [];

  const modelItem = (p: ProviderDto, m: ModelInfo): CommandPaletteItem => {
    const ref = { providerId: p.id, model: m.id };
    return {
      label: m.name || m.id,
      suffix: m.name && m.name !== m.id ? m.id : undefined,
      // Virtualized palettes flatten their groups, so the provider goes on the row.
      prefix: o.providers.length > 1 ? p.name : undefined,
      active: sameModel(ref, o.current),
      onSelect: () => o.onPick(ref),
    };
  };

  for (const p of o.providers) {
    const id = `provider:${p.id}`;
    const state = o.lists[p.id];
    const current =
      o.current?.providerId === p.id && o.current.model
        ? o.current.model
        : undefined;

    if (state?.error && !state.models.length) {
      // Status rows bypass search so failures stay visible while typing.
      const fallback = kindInfo(p.kind)
        .suggestions.filter((s) => !search || matches(s, search))
        .map((s) => modelItem(p, { id: s, name: null }));
      groups.push({
        id,
        label: p.name,
        ignoreFilter: true,
        items: [
          {
            label: "Could not load models",
            suffix: state.error,
            icon: "i-lucide-circle-alert",
            ui: { itemLeadingIcon: "text-error" },
            onSelect: (e: Event) => {
              e.preventDefault();
              o.onRetry(p.id);
            },
          },
          ...fallback,
        ],
      });
      continue;
    }

    if (!state?.loaded) {
      groups.push({
        id,
        label: p.name,
        ignoreFilter: true,
        items: [{ label: "Loading models…", loading: true, disabled: true }],
      });
      continue;
    }

    const models = [...state.models];
    if (current && !models.some((m) => m.id === current)) {
      models.unshift({ id: current, name: null });
    }
    if (!models.length) {
      groups.push({
        id,
        label: p.name,
        ignoreFilter: true,
        items: [{ label: "No models", disabled: true }],
      });
      continue;
    }
    groups.push({
      id,
      label: p.name,
      items: models.map((m) => modelItem(p, m)),
    });
  }

  if (search) {
    const overrides = o.providers
      .filter((p) => !o.lists[p.id]?.models.some((m) => m.id === search))
      .map<CommandPaletteItem>((p) => ({
        label: `Use “${search}”`,
        suffix: o.providers.length > 1 ? p.name : undefined,
        icon: "i-lucide-corner-down-left",
        onSelect: () => o.onPick({ providerId: p.id, model: search }),
      }));
    if (overrides.length) {
      groups.push({ id: "custom", ignoreFilter: true, items: overrides });
    }
  }

  groups.push({
    id: "actions",
    ignoreFilter: true,
    items: [
      {
        label: "Refresh models",
        icon: "i-lucide-refresh-cw",
        onSelect: (e: Event) => {
          e.preventDefault();
          o.onRefresh();
        },
      },
      {
        label: "Manage providers",
        icon: "i-lucide-settings-2",
        onSelect: () => o.onManage(),
      },
    ],
  });

  return groups;
}
