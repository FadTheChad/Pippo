import type { UIMessage } from "ai";
import type { MessageDto } from "../bindings";

type StoredToolCall = {
  id: string;
  name: string;
  arguments: string;
  result?: string;
  isError?: boolean;
};

export function parseJsonOr<T>(raw: string, fallback: T): unknown {
  try {
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

function toolParts(raw: string): UIMessage["parts"] {
  const calls = parseJsonOr<null>(raw, null);
  if (!Array.isArray(calls)) return [];
  const parts: UIMessage["parts"] = [];
  for (const c of calls as StoredToolCall[]) {
    if (!c || typeof c.id !== "string" || typeof c.name !== "string") continue;
    const input = parseJsonOr(c.arguments ?? "", c.arguments);
    parts.push(
      c.isError
        ? {
            type: "dynamic-tool",
            toolCallId: c.id,
            toolName: c.name,
            state: "output-error",
            input,
            errorText: c.result ?? "",
          }
        : {
            type: "dynamic-tool",
            toolCallId: c.id,
            toolName: c.name,
            state: "output-available",
            input,
            output: c.result ?? "",
          },
    );
  }
  return parts;
}

export function toUiMessage(m: MessageDto): UIMessage {
  const parts: UIMessage["parts"] = [];
  if (m.reasoning) {
    parts.push({ type: "reasoning", text: m.reasoning, state: "done" });
  }
  if (m.toolCalls) parts.push(...toolParts(m.toolCalls));
  if (m.content) parts.push({ type: "text", text: m.content });
  return {
    id: m.id,
    role: m.role === "user" ? "user" : "assistant",
    parts,
  };
}

export function textOf(m: UIMessage): string {
  return m.parts.map((p) => (p.type === "text" ? p.text : "")).join("");
}

export function lastWithRole(
  list: UIMessage[],
  role: UIMessage["role"],
  requireParts = false,
): UIMessage | undefined {
  for (let i = list.length - 1; i >= 0; i--) {
    const m = list[i];
    if (m.role === role && (!requireParts || m.parts.length > 0)) return m;
  }
  return undefined;
}
