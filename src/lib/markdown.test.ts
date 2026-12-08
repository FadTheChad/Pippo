import { readFileSync } from "node:fs";
import { parseMarkdown } from "@comark/vue/parse";
import { describe, expect, it } from "vitest";
import { markdownPlugins } from "./markdown";

describe("code highlighting", () => {
  it("preserves distinct, theme-aware tokens through the Markdown plugins", async () => {
    const tree = await parseMarkdown(
      '```javascript\n// greeting\nconst greet = (name) => "Hello " + name;\n```',
      { plugins: markdownPlugins },
    );
    const output = JSON.stringify(tree.nodes);
    for (const token of [
      "comment",
      "keyword",
      "string-expression",
      "function",
    ]) {
      expect(output).toContain(`var(--shiki-token-${token})`);
    }
    expect(output).not.toContain("--shiki-dark");
    const css = readFileSync(
      new URL("../assets/main.css", import.meta.url),
      "utf8",
    );
    // Single CSS-variable themes already react to mode changes. An old
    // dual-theme override would replace valid colors with an unset variable.
    expect(css).not.toContain("var(--shiki-dark)");
  });
});

describe("math and sanitization", () => {
  async function parseNodes(value: string) {
    return (await parseMarkdown(value, { plugins: markdownPlugins })).nodes;
  }

  it("parses inline math inside a paragraph", async () => {
    expect(await parseNodes("$x^2$")).toMatchObject([
      ["p", {}, ["math", { class: "math inline", content: "x^2" }, "x^2"]],
    ]);
  });

  it.each([
    ["$$\n\\frac{a}{b}\n$$", "\\frac{a}{b}"],
    ["\\[\nx\n\\]", "x"],
  ])("parses display math: %s", async (source, content) => {
    expect(await parseNodes(source)).toMatchObject([
      ["math", { class: "math block", content }, content],
    ]);
  });

  it("keeps dollar amounts as plain text", async () => {
    const prices = "costs $100 and $200";
    expect(await parseNodes(prices)).toEqual([["p", {}, prices]]);
  });

  it("strips scripts while preserving surrounding text", async () => {
    expect(
      await parseNodes("before\n\n<script>alert(1)</script>\n\nafter"),
    ).toEqual([
      ["p", {}, "before"],
      ["p", {}, "after"],
    ]);
  });
});
