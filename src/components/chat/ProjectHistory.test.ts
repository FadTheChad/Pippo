// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { isToolUIPart } from "ai";
import { expect, it } from "vitest";
import { toUiMessage } from "../../lib/messages";
import ProjectHistory from "./ProjectHistory.vue";

function render(
  name: string,
  input: Record<string, unknown>,
  receipt: Record<string, unknown>,
) {
  const message = toUiMessage({
    id: "a",
    conversationId: "c",
    createdAt: 1,
    role: "assistant",
    parts: [
      {
        type: "tool",
        name,
        id: "t",
        arguments: JSON.stringify(input),
        result: JSON.stringify(receipt),
        isError: false,
      },
    ],
  });
  const part = message.parts[0];
  if (!isToolUIPart(part)) throw Error("expected a tool");
  return mount(ProjectHistory, {
    props: { part },
    global: {
      stubs: {
        UIcon: true,
        UButton: true,
        UScrollArea: {
          props: ["items"],
          template: '<div><slot v-for="row in items" :item="row"/></div>',
        },
        UChatTool: {
          props: ["text", "suffix"],
          template: "<div>{{text}} {{suffix}}<slot/></div>",
        },
      },
    },
  });
}
const applied = { status: "applied", applied: true };
it("reopens a website as source rather than executing its HTML", async () => {
  const code = "<h1>Example</h1>\n<script>alert(1)</script>";
  const view = render(
    "project_write",
    { content: code, path: "index.html" },
    { ...applied, created: true, path: "index.html" },
  );
  await view.get("button").trigger("click");
  expect(
    view
      .findAll("code")
      .map((line) => line.text())
      .join("\n"),
  ).toBe(code);
  expect(view.findAll(".rail").map((cell) => cell.text())).toEqual(["1", "2"]);
  expect(view.find("script").exists()).toBe(false);
});
it("renders old fragments without bogus end-of-file warnings", async () => {
  const view = render(
    "project_edit",
    { path: "index.html", old: "heading", new: "title" },
    { ...applied, path: "index.html" },
  );
  await view.get("button").trigger("click");
  expect(view.get(".removed code").text()).toBe("heading");
  expect(view.get(".added code").text()).toBe("title");
  expect(view.text()).not.toContain("newline");
  expect(view.text()).not.toContain("Apply");
});
it("numbers a ranged read from the returned source line", async () => {
  const view = render(
    "project_read",
    { path: "a.rs", startLine: 37, endLine: 38 },
    { path: "a.rs", startLine: 37, text: "one\ntwo\n" },
  );
  await view.get("button").trigger("click");
  expect(view.findAll(".rail").map((cell) => cell.text())).toEqual([
    "37",
    "38",
  ]);
});
it("shows the original query even when a file search returns no matches", () => {
  const view = render(
    "project_search",
    { path: "a.vue", query: "<header>" },
    { path: "a.vue", matches: [], truncated: false },
  );
  expect(view.text()).toContain("<header>");
  expect(view.text()).toContain("a.vue");
  expect(view.text()).toContain("No matches");
  expect(view.find("header").exists()).toBe(false);
});
it("keeps glob paths literal and distinguishes pagination from a limited scan", () => {
  const input = { dir: "src", pattern: "**/*.html" };
  const path = `src/${"long/".repeat(35)}<em>.html`;
  const view = render("project_glob", input, {
    ...input,
    entries: [path],
    truncated: true,
    nextOffset: 1,
    scanLimited: false,
  });
  expect(view.text()).toContain(input.pattern);
  expect(view.text()).toContain(path);
  expect(view.find("em").exists()).toBe(false);
  expect(view.text()).toContain("Partial results");
  expect(view.text()).not.toContain("Scan limit");
});
it("pairs each grep snippet with its own path and line, without interpreting markup", () => {
  const input = { dir: "src", query: "<img", pattern: "**/*.vue" };
  const matches = [
    {
      path: `src/${"widgets/".repeat(20)}a.vue`,
      line: 16,
      snippet: "  <img src='a'>\nnext",
      offset: 42,
    },
    { path: "src/b.vue", line: 3, snippet: "<img src='b'>", offset: 12 },
  ];
  const view = render("project_grep", input, {
    ...input,
    matches,
    truncated: true,
    nextOffset: null,
    scanLimited: true,
  });
  expect(view.text()).toContain(input.query);
  expect(view.text()).toContain(input.pattern);
  expect(view.text()).toContain("Scan limit");
  expect(view.find("img").exists()).toBe(false);
  const snippets = view.findAll("code");
  for (const [i, match] of matches.entries()) {
    const snippet = snippets[i].element;
    expect(snippet.textContent).toBe(match.snippet);
    expect(snippet.parentElement?.textContent).toContain(match.path);
    expect(snippet.parentElement?.textContent).toContain(`L${match.line}`);
  }
});
it.each(["project_glob", "project_grep"])(
  "does not report a limited %s scan as exhaustive",
  (name) => {
    const glob = name === "project_glob";
    const input = glob ? { pattern: "*.rs" } : { query: "foo" };
    const page = {
      ...input,
      dir: "",
      [glob ? "entries" : "matches"]: [],
      nextOffset: null,
    };
    const limited = render(name, input, {
      ...page,
      truncated: true,
      scanLimited: true,
    });
    expect(limited.text()).toContain("Scan limit");
    expect(limited.text()).not.toContain("No matches");
    const empty = render(name, input, {
      ...page,
      truncated: false,
      scanLimited: false,
    });
    expect(empty.text()).toContain("No matches");
    expect(empty.text()).not.toContain("Scan limit");
  },
);
it("does not display declined code or invent a snapshot in an older chat", () => {
  const declined = render(
    "project_write",
    { content: "private" },
    { status: "declined", applied: false, path: "index.html" },
  );
  expect(declined.text()).toContain("Declined index.html");
  expect(declined.text()).not.toContain("private");
  expect(render("project_write", {}, applied).text()).toContain("Applied");
});
it("shows exact saved surroundings and file line numbers", async () => {
  const view = render(
    "project_edit",
    { old: "Counter", new: "Test" },
    {
      ...applied,
      path: "counter.html",
      context: {
        before: "<head>\n  <title>Counter</title>\n</head>",
        after: "<head>\n  <title>Test</title>\n</head>",
        startLine: 18,
      },
    },
  );
  await view.get("button").trigger("click");
  expect(view.get(".removed .rail").text()).toContain("19");
  expect(view.get(".added .rail").text()).toContain("19");
  expect(view.findAll(".context code").map((row) => row.text())).toEqual([
    "<head>",
    "</head>",
  ]);
});
