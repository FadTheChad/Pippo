import { describe, expect, it } from "vitest";
import type { ProviderKind } from "../bindings";
import { isValidBaseUrl, kindInfo, providerKinds } from "./providers";

describe("provider kinds", () => {
  it("lists every backend kind once, keyed consistently", () => {
    const kinds: ProviderKind[] = [
      "openai",
      "anthropic",
      "gemini",
      "openrouter",
      "ollama",
      "deepseek",
      "openaiCompatible",
    ];
    expect(providerKinds.map((k) => k.kind).sort()).toEqual([...kinds].sort());
    for (const kind of kinds) expect(kindInfo(kind).kind).toBe(kind);
  });

  it("only requires a base URL for OpenAI-compatible servers", () => {
    expect(
      providerKinds.filter((k) => k.needsBaseUrl).map((k) => k.kind),
    ).toEqual(["openaiCompatible"]);
  });

  it("uses provider-native model ids without vendor prefixes", () => {
    expect(kindInfo("openai").suggestions).toContain("gpt-5.5");
    expect(kindInfo("openrouter").placeholder).toBe(
      "anthropic/claude-sonnet-4.5",
    );
  });
});

describe("isValidBaseUrl", () => {
  it("accepts http(s) URLs only", () => {
    expect(isValidBaseUrl(" http://localhost:11434 ")).toBe(true);
    expect(isValidBaseUrl("https://api.example.com/v1")).toBe(true);
    expect(isValidBaseUrl("localhost:1234")).toBe(false);
    expect(isValidBaseUrl("ftp://x")).toBe(false);
    expect(isValidBaseUrl("")).toBe(false);
  });
});
