import type { UIMessage } from "ai";
import type { MessageDto, MessagePart } from "../bindings";

/** Parsed JSON, or the fallback when raw is not valid JSON. */
export function parseJsonOr(raw: string, fallback: unknown): unknown {
  try {
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

function toUiPart(part: MessagePart): UIMessage["parts"][number] {
  switch (part.type) {
    case "text":
      return { type: "text", text: part.text };
    case "reasoning":
      return { type: "reasoning", text: part.text, state: "done" };
    case "tool": {
      const base = {
        type: "dynamic-tool" as const,
        toolCallId: part.id,
        toolName: part.name,
        // Unparsable arguments stay a raw string.
        input: parseJsonOr(part.arguments, part.arguments),
      };
      if (part.result === null) return { ...base, state: "input-available" };
      return part.isError
        ? { ...base, state: "output-error", errorText: part.result ?? "" }
        : { ...base, state: "output-available", output: part.result ?? "" };
    }
  }
}

export function toUiMessage(m: MessageDto): UIMessage {
  return { id: m.id, role: m.role, parts: m.parts.map(toUiPart) };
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
