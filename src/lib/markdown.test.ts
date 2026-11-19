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
