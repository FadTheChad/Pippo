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
    expect(prettyToolName("project_edit")).toBe("Propose edit");
    expect(prettyToolName("project_write")).toBe("Propose file");
  });

  it("describes live, stuck and failed tools", () => {
    expect(toolStatusText(part({}))).toBe("Web search…");
    expect(toolStatusText(part({}), false)).toBe("Web search interrupted");
    expect(
      toolStatusText(part({ state: "output-error", errorText: "x" })),
    ).toBe("Web search failed");
  });

  it.each([
    ["applied", "Applied"],
    ["declined", "Declined"],
    ["conflict", "Not applied"],
  ])(
    "reports %s after a reviewed edit, even with redacted input",
    (status, label) => {
      const reviewed = part({
        toolName: "project_edit",
        state: "output-available",
        input: {},
        output: JSON.stringify({
          path: "draft.md",
          status,
          applied: status === "applied",
        }),
      });
      expect(toolStatusText(reviewed)).toBe(label);
      expect(toolSuffix(reviewed)).toBe("draft.md");
    },
  );

  it("retains a decision after reloading a chat without the file path", () => {
    const saved = part({
      toolName: "project_write",
      state: "output-available",
      input: {},
      output: JSON.stringify({ status: "applied", applied: true }),
    });
    expect(toolStatusText(saved)).toBe("Applied");
    expect(toolSuffix(saved)).toBeUndefined();
  });

  it("picks and truncates the most relevant argument", () => {
    expect(toolSuffix(part({}))).toBe("rust tauri");
    expect(
      toolSuffix(part({ input: { command: "x".repeat(100) } }))?.length,
    ).toBe(60);
    expect(toolSuffix(part({ input: "raw" }))).toBeUndefined();
  });
});
