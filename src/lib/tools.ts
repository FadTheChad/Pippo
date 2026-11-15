import type { DynamicToolUIPart, ToolUIPart } from "ai";
import { getToolName } from "ai";

export type ToolPart = DynamicToolUIPart | ToolUIPart;

export function toolStatusText(part: ToolPart) {
  const name = getToolName(part);
  if (part.state === "output-error") return `${name} failed`;
  if (part.state === "output-available") return `Ran ${name}`;
  return `Running ${name}`;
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
