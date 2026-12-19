import { describe, expect, it } from "vitest";
import { highlightLines } from "./projectSyntax";

describe("project source highlighting", () => {
  it("keeps HTML tags and unsafe attributes as literal token text", async () => {
    const code =
      '<img src="x" onerror="alert(1)"> &amp; <script>alert(2)</script>';
    const [line] = await highlightLines("public/index.html", code);
    expect(line.map((token) => token.content).join("")).toBe(code);
    expect(
      line.some((token) => token.color?.startsWith("var(--shiki-token-")),
    ).toBe(true);
  });

  it("preserves TypeScript grammar state and row numbers across blank lines", async () => {
    const code =
      "/* first\r\nstill a comment */\r\n\r\nconst n: number = 1;\r\n";
    const rows = await highlightLines("src/example.test.TS", code);
    expect(
      rows.map((row) => row.map((token) => token.content).join("")),
    ).toEqual(code.split("\r\n"));
    expect(rows[1][0].color).toBe("var(--shiki-token-comment)");
    expect(rows[3][0].color).toBe("var(--shiki-token-keyword)");
  });

  it("leaves unknown file types plain even inside a dotted directory", async () => {
    expect(await highlightLines("src.ts/raw.unknown", "<b>raw</b>\n")).toEqual([
      [{ content: "<b>raw</b>" }],
      [{ content: "" }],
    ]);
  });

  it("keeps minified lines intact without highlighting", async () => {
    const content = "const x = 0;".repeat(1000);
    expect(await highlightLines("bundle.js", content)).toEqual([[{ content }]]);
  });
});
