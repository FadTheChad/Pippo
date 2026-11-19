import type { UIMessage } from "ai";
import type { MessageDto } from "../bindings";

type StoredPart = {
  type?: string;
  text?: string;
  id?: string;
  name?: string;
  arguments?: string;
  result?: string;
  isError?: boolean;
};

/** Parsed JSON, or allback when aw is not valid JSON. */
export function parseJsonOr(raw: string, fallback: unknown): unknown {
  try {
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

function toolPart(call: StoredPart): UIMessage["parts"][number] | null {
  if (typeof call.id !== "string" || typeof call.name !== "string") return null;
  const input = parseJsonOr(call.arguments ?? "", call.arguments);
  return call.isError
    ? {
        type: "dynamic-tool",
        toolCallId: call.id,
        toolName: call.name,
        state: "output-error",
        input,
        errorText: call.result ?? "",
      }
    : {
        type: "dynamic-tool",
        toolCallId: call.id,
        toolName: call.name,
        state: "output-available",
        input,
        output: call.result ?? "",
      };
}

function legacyToolParts(raw: string): UIMessage["parts"] {
  const calls = parseJsonOr(raw, null);
  if (!Array.isArray(calls)) return [];
  const parts: UIMessage["parts"] = [];
  for (const call of calls as StoredPart[]) {
    if (!call || typeof call !== "object") continue;
    const part = toolPart(call);
    if (part) parts.push(part);
  }
  return parts;
}

/** Returns null for legacy arrays and malformed/unknown envelopes. */
function orderedParts(raw: string): UIMessage["parts"] | null {
  const value = parseJsonOr(raw, null);
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const envelope = value as { version?: unknown; parts?: unknown };
  if (envelope.version !== 1 || !Array.isArray(envelope.parts)) return null;

  const parts: UIMessage["parts"] = [];
  for (const value of envelope.parts) {
    if (!value || typeof value !== "object") return null;
    const stored = value as StoredPart;
    if (stored.type === "text" && typeof stored.text === "string") {
      parts.push({ type: "text", text: stored.text });
    } else if (stored.type === "reasoning" && typeof stored.text === "string") {
      parts.push({ type: "reasoning", text: stored.text, state: "done" });
    } else if (stored.type === "tool") {
      const part = toolPart(stored);
      if (!part) return null;
      parts.push(part);
    } else {
      return null;
    }
  }
  return parts;
}

export function toUiMessage(m: MessageDto): UIMessage {
  const ordered = m.toolCalls ? orderedParts(m.toolCalls) : null;
  const parts: UIMessage["parts"] = ordered ?? [];
  if (!ordered) {
    if (m.reasoning) {
      parts.push({ type: "reasoning", text: m.reasoning, state: "done" });
    }
    if (m.toolCalls) parts.push(...legacyToolParts(m.toolCalls));
    if (m.content) parts.push({ type: "text", text: m.content });
  }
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
