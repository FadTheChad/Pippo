import { describe, expect, it } from "vitest";
import {
  prettyToolName,
  type ToolPart,
  toolStatusText,
  toolSuffix,
} from "./tools";

const part = (over: Record<string, unknown>) =>
  ({
    type: "dynamic-tool",
    toolCallId: "t",
    toolName: "web_search",
    state: "input-available",
    input: { query: "rust tauri" },
    ...over,
  }) as ToolPart;

describe("tools", () => {
  it("prettifies names", () => {
    expect(prettyToolName("web_search")).toBe("Web search");
  });

  it("describes live, stuck and failed tools", () => {
    expect(toolStatusText(part({}))).toBe("Web search…");
    expect(toolStatusText(part({}), false)).toBe("Web search interrupted");
    expect(
      toolStatusText(part({ state: "output-error", errorText: "x" })),
    ).toBe("Web search failed");
  });

  it("picks and truncates the most relevant argument", () => {
    expect(toolSuffix(part({}))).toBe("rust tauri");
    expect(
      toolSuffix(part({ input: { command: "x".repeat(100) } }))?.length,
    ).toBe(60);
    expect(toolSuffix(part({ input: "raw" }))).toBeUndefined();
  });
});
