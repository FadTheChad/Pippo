// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { toUiMessage } from "../lib/messages";
import ChatMessageContent from "./ChatMessageContent.vue";

vi.mock("./AppMarkdown.vue", () => ({ default: { template: "<div />" } }));
vi.mock("./chat/StudyCitations.vue", () => ({
  default: { template: "<div />" },
}));
it("shows recovery guidance without exposing raw arguments until a tool is expanded", async () => {
  const message = toUiMessage({
    id: "a",
    role: "assistant",
    createdAt: 0,
    conversationId: "c",
    parts: [
      {
        type: "tool",
        name: "project_read",
        id: "r",
        arguments: JSON.stringify({ path: "field.txt", offset: 300 }),
        isError: true,
        result: "File changed. Read it again.",
      },
    ],
  });
  const view = mount(ChatMessageContent, {
    props: { message },
    global: {
      stubs: {
        UChatTool: {
          props: ["text"],
          data: () => ({ open: false }),
          template:
            '<div><button @click="open=!open">{{text}}</button><slot v-if="open"/></div>',
        },
      },
    },
  });
  expect(view.get("[role=status]").text()).toBe("File changed. Read it again.");
  expect(view.text()).not.toContain("offset");
  await view.get("button").trigger("click");
  expect(view.get("pre").text()).toContain("300");
  expect(view.get("pre").text()).not.toContain("File changed");
  view.unmount();
});
