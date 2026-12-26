// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from "vitest";
import { effectScope, nextTick, ref } from "vue";
import { commands, type ProviderKind, type ThinkingOptions } from "../bindings";
import {
  effectiveThinkingFor,
  forgetThinking,
  promoteThinking,
  thinkingFor,
  useThinking,
} from "./useThinking";

vi.mock("../bindings", () => ({ commands: { thinkingOptions: vi.fn() } }));
const lookup = vi.mocked(commands.thinkingOptions);
const model = { providerId: "original", model: "A" };

function setup() {
  const context = ref<string | null>("new:draft");
  const current = ref<typeof model | null>(model);
  const kind = ref<ProviderKind | undefined>("openai");
  const scope = effectScope();
  const controls = scope.run(() => useThinking(context, current, kind));
  if (!controls) throw new Error("inactive test scope");
  return { ...controls, scope, context, current, kind };
}

afterEach(() => {
  lookup.mockReset();
  forgetThinking("new:draft");
  forgetThinking("chat");
});

it("keeps explicit off through promotion but never applies it to another model or profile", async () => {
  lookup.mockResolvedValue({ levels: ["off", "high"], fallback: false });
  const bar = setup();
  try {
    await nextTick();
    bar.select(1);
    promoteThinking("new:draft", "chat");
    bar.context.value = "chat";
    expect(thinkingFor("new:draft", model)).toBeNull();
    expect(thinkingFor("chat", model)).toBe("off");
    bar.current.value = { ...model, providerId: "other" };
    expect(bar.position.value).toBe(0);
    expect(thinkingFor("chat", bar.current.value)).toBeNull();
    expect(thinkingFor("chat", { ...model, model: "B" })).toBeNull();
    bar.current.value = model;
    bar.select(0);
    expect(thinkingFor("chat", model)).toBeNull();
  } finally {
    bar.scope.stop();
  }
});

it("restores each profile and model separately and resets only the current choice", async () => {
  lookup.mockResolvedValue({ levels: ["off", "high"], fallback: false });
  const bar = setup();
  const other = { ...model, providerId: "other" };
  const second = { ...model, model: "B" };
  try {
    await nextTick();
    bar.select(1);
    bar.current.value = other;
    bar.select(2);
    bar.current.value = second;
    await nextTick();
    bar.select(2);
    promoteThinking("new:draft", "chat");
    bar.context.value = "chat";
    bar.current.value = other;
    await nextTick();
    bar.select(0);
    vi.resetModules();
    const restored = await import("./useThinking");
    expect(restored.thinkingFor("chat", model)).toBe("off");
    expect(restored.thinkingFor("chat", other)).toBeNull();
    expect(restored.thinkingFor("chat", second)).toBe("high");
    restored.promoteThinking("chat", "new:draft");
    expect(restored.thinkingFor("new:draft", second)).toBe("high");
    vi.resetModules();
    const again = await import("./useThinking");
    expect(again.thinkingFor("chat", second)).toBeNull();
    expect(again.thinkingFor("new:draft", second)).toBeNull();
  } finally {
    bar.scope.stop();
  }
});

it("ignores late capabilities when changing providers, even for the same model ID", async () => {
  const first = Promise.withResolvers<ThinkingOptions>();
  lookup.mockReturnValueOnce(first.promise).mockResolvedValueOnce({
    levels: ["off", "extraHigh", "max"],
    fallback: true,
  });
  const bar = setup();
  try {
    bar.kind.value = "openaiCompatible";
    await nextTick();
    first.resolve({ levels: ["high"], fallback: false });
    await nextTick();
    expect(bar.fallback.value).toBe(true);
    bar.select(2);
    expect(thinkingFor("new:draft", model)).toBe("extraHigh");
    bar.select(3);
    expect(thinkingFor("new:draft", model)).toBe("max");
    bar.select(0);
    expect(thinkingFor("new:draft", model)).toBeNull();
  } finally {
    bar.scope.stop();
  }
});

it("does not apply the previous model's stops during a switch or failed lookup", async () => {
  const other = { ...model, model: "B" };
  lookup
    .mockResolvedValueOnce({ levels: ["high"], fallback: false })
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ levels: ["low"], fallback: false });
  const bar = setup();
  try {
    await nextTick();
    bar.select(1);
    bar.current.value = other;
    bar.select(1);
    expect(thinkingFor("new:draft", other)).toBeNull();
    expect(bar.loading.value).toBe(true);
    await nextTick();
    expect(bar.loading.value).toBe(false);
    expect(bar.unavailable.value).toBe(true);
    bar.select(0);
    expect(thinkingFor("new:draft", model)).toBe("high");
    bar.current.value = { ...model, model: "C" };
    await nextTick();
    expect(bar.unavailable.value).toBe(false);
    expect(bar.loading.value).toBe(false);
    expect(bar.options.value).toEqual(["low"]);
  } finally {
    bar.scope.stop();
  }
});

it.each(["unavailable", "unsupported"])(
  "uses Auto instead of an %s saved effort and allows reset",
  async (reason) => {
    lookup.mockResolvedValueOnce({ levels: ["high"], fallback: false });
    if (reason === "unsupported")
      lookup.mockResolvedValueOnce({ levels: ["low"], fallback: false });
    else lookup.mockRejectedValueOnce(new Error("offline"));
    const bar = setup();
    try {
      await nextTick();
      bar.select(1);
      expect(effectiveThinkingFor("new:draft", model, "openai")).toBe("high");
      bar.context.value = null;
      bar.context.value = "new:draft";
      expect(bar.effort.value).toBeNull();
      expect(effectiveThinkingFor("new:draft", model, "openai")).toBeNull();
      await nextTick();
      expect(bar.remembered.value).toBe("high");
      expect(bar.position.value).toBe(0);
      expect(effectiveThinkingFor("new:draft", model, "openai")).toBeNull();
      bar.select(0);
      expect(thinkingFor("new:draft", model)).toBeNull();
    } finally {
      bar.scope.stop();
    }
  },
);

it("ignores a late failure during a new lookup and resets outside chats", async () => {
  const first = Promise.withResolvers<ThinkingOptions>();
  const second = Promise.withResolvers<ThinkingOptions>();
  lookup.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
  const bar = setup();
  try {
    bar.current.value = { ...model, model: "B" };
    first.reject(new Error("offline"));
    await nextTick();
    expect(bar.loading.value).toBe(true);
    expect(bar.unavailable.value).toBe(false);
    bar.context.value = null;
    second.resolve({ levels: ["high"], fallback: false });
    await nextTick();
    expect(bar.loading.value).toBe(false);
    expect(bar.options.value).toEqual([]);
    bar.current.value = null;
    bar.context.value = "chat";
    bar.current.value = { ...model, model: "" };
    bar.kind.value = undefined;
    bar.current.value = model;
    bar.select(1);
    expect(thinkingFor("chat", model)).toBeNull();
    expect(lookup).toHaveBeenCalledTimes(2);
  } finally {
    bar.scope.stop();
  }
});
