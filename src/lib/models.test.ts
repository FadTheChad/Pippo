import { describe, expect, it, vi } from "vitest";
import type { ProviderDto_Serialize as ProviderDto } from "../bindings";
import {
  buildPickerGroups,
  type ModelListState,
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
    search: "",
    onPick: vi.fn(),
    onRetry: vi.fn(),
    onRefresh: vi.fn(),
    onManage: vi.fn(),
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
    expect(groups.map((g) => g.id)).toEqual(["provider:a", "actions"]);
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
      active: true,
    });
  });

  it("shows unfiltered loading and error rows with fallback suggestions", () => {
    const onRetry = vi.fn();
    const groups = buildPickerGroups(
      options({
        providers: [provider("a"), provider("b")],
        lists: { b: list([], { loaded: false, error: "401" }) },
        search: "mini",
        onRetry,
      }),
    );
    const [loading, failed] = groups;
    expect(loading).toMatchObject({ ignoreFilter: true });
    expect(loading?.items?.[0]).toMatchObject({ loading: true });
    expect(failed).toMatchObject({ ignoreFilter: true });
    const event = new Event("select", { cancelable: true });
    failed?.items?.[0]?.onSelect?.(event);
    expect(onRetry).toHaveBeenCalledWith("b");
    expect(event.defaultPrevented).toBe(true);
    // Suggestions are filtered by the search term by hand.
    expect(failed?.items?.slice(1).map((i) => i.label)).toEqual(["gpt-5-mini"]);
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
    const groups = buildPickerGroups(
      options({
        providers: [provider("a", "A"), provider("b", "B")],
        lists: { a: list(["exact"]), b: list([]) },
        search: " exact ",
        onPick,
      }),
    );
    const custom = groups.find((g) => g.id === "custom");
    expect(custom?.items?.map((i) => [i.label, i.suffix])).toEqual([
      ["Use “exact”", "B"],
    ]);
    custom?.items?.[0]?.onSelect?.(new Event("select"));
    expect(onPick).toHaveBeenCalledWith({ providerId: "b", model: "exact" });
  });
});
