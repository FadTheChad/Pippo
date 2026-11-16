export interface Provider {
  id: string;
  label: string;
  prefix: string;
  hint: string;
  models: string[];
  needsKey: boolean;
  defaultBaseUrl?: string;
  custom?: boolean;
}

export const providers: Provider[] = [
  {
    id: "openai",
    label: "OpenAI",
    prefix: "openai/",
    hint: "gpt-5.5",
    models: ["gpt-5.5", "gpt-5-mini", "gpt-4.1"],
    needsKey: true,
  },
  {
    id: "anthropic",
    label: "Anthropic",
    prefix: "anthropic/",
    hint: "claude-sonnet-5-5",
    models: ["claude-sonnet-5-5", "claude-sonnet-4-5", "claude-haiku-4-5"],
    needsKey: true,
  },
  {
    id: "gemini",
    label: "Google Gemini",
    prefix: "gemini/",
    hint: "gemini-2.5-pro",
    models: ["gemini-2.5-pro", "gemini-2.5-flash"],
    needsKey: true,
  },
  {
    id: "openrouter",
    label: "OpenRouter",
    prefix: "openrouter/",
    hint: "vendor/model",
    models: ["anthropic/claude-sonnet-4.5", "openai/gpt-5"],
    needsKey: true,
  },
  {
    id: "ollama",
    label: "Ollama",
    prefix: "ollama/",
    hint: "llama3",
    models: ["llama3", "qwen3"],
    needsKey: false,
    defaultBaseUrl: "http://localhost:11434",
  },
  {
    id: "deepseek",
    label: "DeepSeek",
    prefix: "deepseek/",
    hint: "deepseek-chat",
    models: ["deepseek-chat", "deepseek-reasoner"],
    needsKey: true,
  },
  {
    id: "custom",
    label: "Custom",
    prefix: "openai/",
    hint: "model",
    models: [],
    needsKey: false,
    custom: true,
  },
];

export const defaultProvider = providers[0] as Provider;

export function getProvider(id: string): Provider | undefined {
  return providers.find((p) => p.id === id);
}

export function detectProvider(
  model: string,
  baseUrl?: string | null,
): Provider | undefined {
  const m = model.trim();
  const custom = providers.find((p) => p.custom);
  const match = providers.find((p) => !p.custom && m.startsWith(p.prefix));
  if (match?.prefix === custom?.prefix && baseUrl?.trim()) return custom;
  return match;
}

export function modelName(provider: Provider, model: string): string {
  const m = model.trim();
  return m.startsWith(provider.prefix) ? m.slice(provider.prefix.length) : m;
}

export function buildModel(provider: Provider, name: string): string {
  let n = name.trim();
  if (n.startsWith(provider.prefix)) n = n.slice(provider.prefix.length);
  return n ? provider.prefix + n : "";
}
