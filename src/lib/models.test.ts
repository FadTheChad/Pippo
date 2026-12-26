import { describe, expect, it, vi } from "vitest";
import type { ProviderDto_Serialize as ProviderDto } from "../bindings";
import {
  buildPickerGroups,
  type ModelListState,
  manualModelGroup,
  type PickerOptions,
  resolveModel,
} from "./models";

const provider = (id: string, name = id): ProviderDto => ({
  id,
  kind: "openai",
  name,
  baseUrl: null,
  hasApiKey: true,
});

const list = (ids: string[], extra?: Partial<ModelListState>) => ({
  models: ids.map((id) => ({ id, name: null })),
  loading: false,
  loaded: true,
  error: "",
  ...extra,
});

describe("resolveModel", () => {
  const a = provider("a");
  const b = provider("b");

  it("prefers the conversation model while its provider exists", () => {
    const own = { providerId: "b", model: "x" };
    const def = { providerId: "a", model: "y" };
    expect(resolveModel(own, def, [a, b])).toBe(own);
    expect(resolveModel(own, def, [a])).toBe(def);
  });

  it("falls back to the first provider without a model, then none", () => {
    const stale = { providerId: "gone", model: "x" };
    expect(resolveModel(stale, stale, [a, b])).toEqual({
      providerId: "a",
      model: "",
    });
    expect(resolveModel(null, null, [])).toBeNull();
  });
});

function options(overrides: Partial<PickerOptions>): PickerOptions {
  return {
    providers: [],
    lists: {},
    current: null,
    onPick: vi.fn(),
    onRetry: vi.fn(),
    ...overrides,
  };
}

describe("buildPickerGroups", () => {
  it("groups models per connection and marks the current one", () => {
    const onPick = vi.fn();
    const groups = buildPickerGroups(
      options({
        providers: [provider("a", "Work")],
        lists: { a: list(["m1", "m2"]) },
        current: { providerId: "a", model: "m2" },
        onPick,
      }),
    );
    const items = groups[0]?.items ?? [];
    expect(groups[0]?.label).toBe("Work");
    expect(items.map((i) => [i.label, i.active])).toEqual([
      ["m1", false],
      ["m2", true],
    ]);
    items[0]?.onSelect?.(new Event("select"));
    expect(onPick).toHaveBeenCalledWith({ providerId: "a", model: "m1" });
  });

  it("keeps a current model the provider does not list", () => {
    const groups = buildPickerGroups(
      options({
        providers: [provider("a")],
        lists: { a: list(["m1"]) },
        current: { providerId: "a", model: "custom" },
      }),
    );
    expect(groups[0]?.items?.[0]).toMatchObject({
      label: "custom",
      suffix: "Previously selected",
      active: true,
    });
  });

  it("keeps failures actionable without offering example IDs as real models", () => {
    const o = options({
      providers: [provider("a"), provider("b")],
      lists: { b: list([], { loaded: false, error: "401" }) },
    });
    const [loading, failed] = buildPickerGroups(o);
    expect(loading?.items?.[0]).toMatchObject({
      loading: true,
      disabled: true,
    });
    expect(failed?.ignoreFilter).toBe(true);
    for (const item of failed?.items ?? []) {
      const event = new Event("select", { cancelable: true });
      item.onSelect?.(event);
      expect(event.defaultPrevented).toBe(true);
    }
    expect(o.onRetry).toHaveBeenCalledWith("b");
    expect(o.onPick).not.toHaveBeenCalled();
    expect(manualModelGroup(o, "   ")).toBeNull();
    manualModelGroup(o, " mine ")?.items?.[1]?.onSelect?.(new Event("select"));
    expect(o.onPick).toHaveBeenCalledWith({ providerId: "b", model: "mine" });
  });

  it("retains previously discovered models and offers retry after a failed refresh", () => {
    const o = options({
      providers: [provider("a")],
      lists: { a: list(["available"], { error: "offline" }) },
    });
    const [warning, models] = buildPickerGroups(o);
    warning?.items?.[0]?.onSelect?.(new Event("select"));
    expect(o.onRetry).toHaveBeenCalledWith("a");
    models?.items?.[0]?.onSelect?.(new Event("select"));
    expect(o.onPick).toHaveBeenCalledWith({
      providerId: "a",
      model: "available",
    });
  });

  it("lists every model, naming the provider when there are several", () => {
    const ids = Array.from({ length: 120 }, (_, i) => `model-${i}`);
    const groups = buildPickerGroups(
      options({
        providers: [provider("a", "Work"), provider("b", "Home")],
        lists: { a: list(ids), b: list(["m1"]) },
      }),
    );
    expect(groups[0]?.items).toHaveLength(120);
    expect(groups[0]?.items?.[0]?.prefix).toBe("Work");
    expect(groups[1]?.items?.[0]?.prefix).toBe("Home");
    expect(groups[0]?.ignoreFilter).toBeUndefined();

    const single = buildPickerGroups(
      options({ providers: [provider("a")], lists: { a: list(ids) } }),
    );
    expect(single[0]?.items?.[0]?.prefix).toBeUndefined();
  });

  it("offers the typed id as an override unless it is listed", () => {
    const onPick = vi.fn();
    const custom = manualModelGroup(
      options({
        providers: [provider("a", "A"), provider("b", "B")],
        lists: { a: list(["exact"]), b: list([]) },
        onPick,
      }),
      " exact ",
    );
    expect(custom?.items).toMatchObject([{ prefix: "B", suffix: "Manual ID" }]);
    custom?.items?.[0]?.onSelect?.(new Event("select"));
    expect(onPick).toHaveBeenCalledWith({ providerId: "b", model: "exact" });
  });
});
