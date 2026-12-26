import { nextTick } from "vue";
import type { ProviderKind } from "../bindings";

export interface ProviderKindInfo {
  kind: ProviderKind;
  label: string;
  needsKey: boolean;
  defaultBaseUrl?: string;
  /** Base URL is required (no built-in endpoint). */
  needsBaseUrl?: boolean;
  /** Example for an empty input only, never a selection. */
  exampleId?: string;
}

// `satisfies` makes a new backend kind a compile error until it is listed here.
const KINDS = {
  openai: {
    kind: "openai",
    label: "OpenAI",
    needsKey: true,
    exampleId: "gpt-5.5",
  },
  anthropic: {
    kind: "anthropic",
    label: "Anthropic",
    needsKey: true,
    exampleId: "claude-sonnet-4-5",
  },
  gemini: {
    kind: "gemini",
    label: "Google Gemini",
    needsKey: true,
    exampleId: "gemini-2.5-pro",
  },
  openrouter: {
    kind: "openrouter",
    label: "OpenRouter",
    needsKey: true,
    exampleId: "anthropic/claude-sonnet-4.5",
  },
  ollama: {
    kind: "ollama",
    label: "Ollama",
    needsKey: false,
    defaultBaseUrl: "http://localhost:11434",
    exampleId: "llama3",
  },
  deepseek: {
    kind: "deepseek",
    label: "DeepSeek",
    needsKey: true,
    exampleId: "deepseek-chat",
  },
  openaiCompatible: {
    kind: "openaiCompatible",
    label: "OpenAI-compatible",
    needsKey: false,
    needsBaseUrl: true,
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

/** Wait for validation errors and any expanded Advanced fields to render. */
export async function focusInvalidProvider(formId: string) {
  await nextTick();
  const field = document
    .getElementById(formId)
    ?.querySelector<HTMLInputElement>('input[aria-invalid="true"]');
  field?.focus({ preventScroll: true });
  field?.scrollIntoView({ block: "center" });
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
