import { describe, expect, it } from "vitest";
import {
  buildModel,
  detectProvider,
  getProvider,
  modelName,
  providers,
} from "./providers";

const p = (id: string) => {
  const found = getProvider(id);
  if (!found) throw new Error(id);
  return found;
};

describe("detectProvider", () => {
  it("matches by prefix", () => {
    expect(detectProvider("anthropic/claude-sonnet-5-5")?.id).toBe("anthropic");
    expect(detectProvider("openrouter/anthropic/x")?.id).toBe("openrouter");
    expect(detectProvider("ollama/llama3", "http://localhost:11434")?.id).toBe(
      "ollama",
    );
  });

  it("treats openai/ with a base URL as custom", () => {
    expect(detectProvider("openai/gpt-5.5")?.id).toBe("openai");
    expect(detectProvider("openai/foo", "  ")?.id).toBe("openai");
    expect(detectProvider("openai/foo", "http://localhost:1234/v1")?.id).toBe(
      "custom",
    );
  });

  it("returns undefined for unknown or empty models", () => {
    expect(detectProvider("")).toBeUndefined();
    expect(detectProvider("mystery/model")).toBeUndefined();
  });
});

describe("buildModel", () => {
  it("prepends the prefix", () => {
    expect(buildModel(p("anthropic"), " claude-x ")).toBe("anthropic/claude-x");
    expect(buildModel(p("custom"), "foo")).toBe("openai/foo");
  });

  it("does not double the prefix and keeps nested slashes", () => {
    expect(buildModel(p("openai"), "openai/gpt-5.5")).toBe("openai/gpt-5.5");
    expect(buildModel(p("openrouter"), "anthropic/claude")).toBe(
      "openrouter/anthropic/claude",
    );
  });

  it("returns empty for an empty name", () => {
    expect(buildModel(p("openai"), "  ")).toBe("");
    expect(buildModel(p("openai"), "openai/")).toBe("");
  });

  it("round-trips with modelName for every provider", () => {
    for (const provider of providers) {
      const full = buildModel(provider, "a/b");
      expect(modelName(provider, full)).toBe("a/b");
    }
  });
});
