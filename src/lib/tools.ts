import type { DynamicToolUIPart, ToolUIPart } from "ai";
import { getToolName } from "ai";

export type ToolPart = DynamicToolUIPart | ToolUIPart;

const SUFFIX_KEYS = [
  "query",
  "command",
  "url",
  "path",
  "file_path",
  "pattern",
  "q",
];

export function prettyToolName(name: string) {
  const words = name.replace(/[_-]+/g, " ").trim();
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : name;
}

export function toolStatusText(part: ToolPart, live = true) {
  const name = prettyToolName(getToolName(part));
  if (part.state === "output-error") return `${name} failed`;
  if (part.state === "output-available") return name;
  return live ? `${name}…` : `${name} interrupted`;
}

export function toolSuffix(part: ToolPart, max = 60) {
  const input = part.input;
  if (!input || typeof input !== "object") return undefined;
  const record = input as Record<string, unknown>;
  for (const key of SUFFIX_KEYS) {
    const value = record[key];
    if (typeof value === "string" && value.trim()) {
      const text = value.trim().replace(/\s+/g, " ");
      return text.length > max ? `${text.slice(0, max - 1)}…` : text;
    }
  }
  return undefined;
}

export function formatToolPart(part: ToolPart) {
  const sections: string[] = [];
  if (part.input !== undefined) {
    const input =
      typeof part.input === "string"
        ? part.input
        : JSON.stringify(part.input, null, 2);
    sections.push(`Input\n${input}`);
  }
  if (part.state === "output-available") {
    sections.push(`Output\n${part.output}`);
  } else if (part.state === "output-error") {
    sections.push(`Error\n${part.errorText}`);
  }
  return sections.join("\n\n");
}
