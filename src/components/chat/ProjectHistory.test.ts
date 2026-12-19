// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { isToolUIPart } from "ai";
import { expect, it } from "vitest";
import { toUiMessage } from "../../lib/messages";
import ProjectHistory from "./ProjectHistory.vue";

function render(
  name: string,
  input: Record<string, string>,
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
