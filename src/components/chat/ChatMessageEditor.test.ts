// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import ChatMessageEditor from "./ChatMessageEditor.vue";

describe("editing a chat message", () => {
  it("does not resend during IME composition or a newline; Enter submits the edited text", async () => {
    const wrapper = mount(ChatMessageEditor, {
      props: { text: "original" },
      global: {
        stubs: {
          UTextarea: {
            props: ["modelValue"],
            template:
              '<textarea :value="modelValue" @input="$emit(\'update:modelValue\',$event.target.value)" />',
          },
          UButton: { props: ["label"], template: "<button>{{label}}</button>" },
        },
      },
    });
    const field = wrapper.get("textarea");
    await field.setValue(" edited ");
    await field.trigger("keydown", { key: "Enter", isComposing: true });
    await field.trigger("keydown", { key: "Enter", shiftKey: true });
    expect(wrapper.emitted("save")).toBeUndefined();
    await field.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("save")).toEqual([["edited"]]);
    wrapper.unmount();
  });
});
