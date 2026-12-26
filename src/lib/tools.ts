import type { DynamicToolUIPart, ToolUIPart } from "ai";
import { getToolName } from "ai";
import { parseJsonOr } from "./messages";

export type ToolPart = DynamicToolUIPart | ToolUIPart;

const SUFFIX_KEYS = [
  "query",
  "command",
  "url",
  "path",
  "pattern",
  "dir",
  "file_path",
  "q",
];

const toolLabels: Record<string, string> = {
  project_write: "Propose file",
  project_edit: "Propose edit",
  project_list: "List folder",
  project_glob: "Find files",
  project_grep: "Search files",
  project_read: "Read file",
  project_search: "Search file",
};

export function prettyToolName(name: string) {
  if (Object.hasOwn(toolLabels, name)) return toolLabels[name];
  const words = name.replace(/[_-]+/g, " ").trim();
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : name;
}

function decision(part: ToolPart) {
  if (
    part.state !== "output-available" ||
    !["project_edit", "project_write"].includes(getToolName(part))
  )
    return;
  const result =
    typeof part.output === "string"
      ? parseJsonOr(part.output, null)
      : part.output;
  if (!result || typeof result !== "object" || !("status" in result)) return;
  const path =
    "path" in result && typeof result.path === "string"
      ? result.path
      : undefined;
  if (
    result.status === "applied" &&
    "applied" in result &&
    result.applied === true
  )
    return {
      label: !path
        ? "Applied"
        : "created" in result && result.created === true
          ? "Created"
          : "Edited",
      path,
    };
  if (result.status === "declined") return { label: "Declined", path };
  if (result.status === "conflict") return { label: "Not applied", path };
}

export function toolStatusText(part: ToolPart, live = true) {
  const name = prettyToolName(getToolName(part));
  if (part.state === "output-error") return `${name} failed`;
  if (part.state === "output-available") return decision(part)?.label ?? name;
  if (live) return `${name}…`;
  switch (getToolName(part)) {
    case "project_edit":
      return "Edit interrupted";
    case "project_write":
      return "File change interrupted";
    case "project_grep":
    case "project_search":
    case "search_books":
      return "Search interrupted";
    default:
      return `${name} interrupted`;
  }
}

export function toolSuffix(part: ToolPart, max = 60) {
  const reviewed = decision(part);
  if (reviewed?.path)
    return reviewed.path.length > max
      ? `${reviewed.path.slice(0, max - 1)}…`
      : reviewed.path;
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

function hasContent(value: unknown) {
  if (value == null) return false;
  if (typeof value === "string")
    return !/^(?:\s*|\s*(?:\{\s*\}|\[\s*\]|null)\s*)$/.test(value);
  return typeof value !== "object" || Object.keys(value).length > 0;
}

export function hasToolDetails(part: ToolPart) {
  return (
    hasContent(part.input) ||
    (part.state === "output-available" && hasContent(part.output))
  );
}

export function formatToolPart(part: ToolPart) {
  const sections: string[] = [];
  if (hasContent(part.input)) {
    const input =
      typeof part.input === "string"
        ? part.input
        : JSON.stringify(part.input, null, 2);
    sections.push(`Input\n${input}`);
  }
  if (part.state === "output-available" && hasContent(part.output)) {
    const output =
      typeof part.output === "string"
        ? part.output
        : JSON.stringify(part.output, null, 2);
    sections.push(`Output\n${output}`);
  }
  return sections.join("\n\n");
}
