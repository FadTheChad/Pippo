import { describe, expect, it } from "vitest";
import type { ProviderKind } from "../bindings";
import {
  isValidBaseUrl,
  kindInfo,
  providerKinds,
  validateProvider,
} from "./providers";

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

describe("validateProvider", () => {
  const state = {
    kind: "openai" as ProviderKind,
    name: "OpenAI",
    baseUrl: "",
    apiKey: "key",
  };
  const validate = (changes: Partial<typeof state>, keepingKey = false) =>
    validateProvider({ ...state, ...changes }, { keepingKey });

  it("requires a nonblank name of at most 60 trimmed characters", () => {
    expect(validate({ name: "   " })).toEqual([
      { name: "name", message: "Enter a name" },
    ]);
    expect(validate({ name: "x".repeat(61) })).toEqual([
      { name: "name", message: "Use at most 60 characters" },
    ]);
    expect(validate({ name: ` ${"x".repeat(60)} ` })).toEqual([]);
  });

  it("checks supplied URLs and requires one for compatible servers", () => {
    expect(validate({ baseUrl: "localhost:1234" })).toEqual([
      { name: "baseUrl", message: "Use a full http(s) URL" },
    ]);
    expect(validate({ kind: "openaiCompatible", baseUrl: " " })).toEqual([
      { name: "baseUrl", message: "Enter the server URL" },
    ]);
    expect(
      validate({
        kind: "openaiCompatible",
        baseUrl: " http://localhost:1234/v1 ",
        apiKey: "",
      }),
    ).toEqual([]);
    expect(validate({ kind: "ollama", apiKey: "" })).toEqual([]);
  });

  it("requires a key unless keeping an existing one for a keyed provider", () => {
    expect(validate({ apiKey: " " })).toEqual([
      { name: "apiKey", message: "Enter an API key" },
    ]);
    expect(validate({ apiKey: "" }, true)).toEqual([]);
  });
});
