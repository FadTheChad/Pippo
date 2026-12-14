import type { ProviderKind } from "../bindings";

export interface ProviderKindInfo {
  kind: ProviderKind;
  label: string;
  needsKey: boolean;
  defaultBaseUrl?: string;
  /** Base URL is required (no built-in endpoint). */
  needsBaseUrl?: boolean;
  placeholder: string;
  /** Offered in the picker only when listing models fails. */
  suggestions: string[];
}

// `satisfies` makes a new backend kind a compile error until it is listed here.
const KINDS = {
  openai: {
    kind: "openai",
    label: "OpenAI",
    needsKey: true,
    placeholder: "gpt-5.5",
    suggestions: ["gpt-5.5", "gpt-5-mini", "gpt-4.1"],
  },
  anthropic: {
    kind: "anthropic",
    label: "Anthropic",
    needsKey: true,
    placeholder: "claude-sonnet-4-5",
    suggestions: ["claude-sonnet-4-5", "claude-haiku-4-5"],
  },
  gemini: {
    kind: "gemini",
    label: "Google Gemini",
    needsKey: true,
    placeholder: "gemini-2.5-pro",
    suggestions: ["gemini-2.5-pro", "gemini-2.5-flash"],
  },
  openrouter: {
    kind: "openrouter",
    label: "OpenRouter",
    needsKey: true,
    placeholder: "anthropic/claude-sonnet-4.5",
    suggestions: ["anthropic/claude-sonnet-4.5", "openai/gpt-5"],
  },
  ollama: {
    kind: "ollama",
    label: "Ollama",
    needsKey: false,
    defaultBaseUrl: "http://localhost:11434",
    placeholder: "llama3",
    suggestions: [],
  },
  deepseek: {
    kind: "deepseek",
    label: "DeepSeek",
    needsKey: true,
    placeholder: "deepseek-chat",
    suggestions: ["deepseek-chat", "deepseek-reasoner"],
  },
  openaiCompatible: {
    kind: "openaiCompatible",
    label: "OpenAI-compatible",
    needsKey: false,
    needsBaseUrl: true,
    placeholder: "model",
    suggestions: [],
  },
} satisfies { [K in ProviderKind]: ProviderKindInfo & { kind: K } };

export const providerKinds: readonly ProviderKindInfo[] = Object.values(KINDS);

export function kindInfo(kind: ProviderKind): ProviderKindInfo {
  return KINDS[kind];
}

export function changeKind(
  state: { kind: ProviderKind; name: string; baseUrl: string; apiKey: string },
  kind: ProviderKind,
) {
  if (state.kind === kind) return;
  if (state.name.trim() === kindInfo(state.kind).label)
    state.name = kindInfo(kind).label;
  Object.assign(state, { kind, baseUrl: "", apiKey: "" });
}

export function isValidBaseUrl(url: string): boolean {
  return /^https?:\/\/\S+$/i.test(url.trim());
}

export function validateProvider(
  state: { kind: ProviderKind; name: string; baseUrl: string; apiKey: string },
  opts: { keepingKey: boolean },
): { name: string; message: string }[] {
  const errors: { name: string; message: string }[] = [];
  const info = kindInfo(state.kind);
  const name = state.name.trim();
  if (!name) errors.push({ name: "name", message: "Enter a name" });
  else if (name.length > 60) {
    errors.push({ name: "name", message: "Use at most 60 characters" });
  }
  const url = state.baseUrl.trim();
  if (url && !isValidBaseUrl(url)) {
    errors.push({ name: "baseUrl", message: "Use a full http(s) URL" });
  } else if (!url && info.needsBaseUrl) {
    errors.push({ name: "baseUrl", message: "Enter the server URL" });
  }
  if (info.needsKey && !opts.keepingKey && !state.apiKey.trim()) {
    errors.push({ name: "apiKey", message: "Enter an API key" });
  }
  return errors;
}
