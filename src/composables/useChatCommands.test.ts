// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { defineComponent, ref } from "vue";
import { useChatCommands } from "./useChatCommands";

function setup() {
  const execute = vi.fn().mockResolvedValue(undefined);
  const input = ref("/settings");
  const component = defineComponent({
    setup() {
      return useChatCommands(
        input,
        () => ({
          isDraft: false,
          pinned: false,
          canRegenerate: false,
        }),
        execute,
      );
    },
    template:
      '<textarea @keydown.capture="onCommandKey" @focus="promptFocused=true" @blur="promptFocused=false"/>',
  });
  return { view: mount(component), input, execute };
}

it("sends dismissed commands literally even after changing focus, until the draft changes", async () => {
  const { view, input, execute } = setup();
  try {
    await view.trigger("focus");
    await view.trigger("keydown", { key: "Escape", isComposing: true });
    expect(view.vm.menuOpen).toBe(true);
    await view.trigger("keydown", { key: "Escape" });
    await view.trigger("blur");
    await view.trigger("focus");
    expect(view.vm.submitCommand()).toBe(false);
    expect(input.value).toBe("/settings");
    expect(execute).not.toHaveBeenCalled();
    input.value = "/setting";
    expect(view.vm.submitCommand()).toBe(true);
    expect(execute).toHaveBeenCalledWith("settings");
  } finally {
    view.unmount();
  }
});

it("submits the keyboard selection when a pointer press moves focus to Send", async () => {
  const { view, input, execute } = setup();
  try {
    input.value = "/";
    await view.trigger("focus");
    await view.trigger("keydown", { key: "ArrowDown" });
    const chosen = view.vm.selected;
    expect(chosen?.id).not.toBe(view.vm.matches[0].id);
    await view.trigger("blur");
    expect(view.vm.submitCommand()).toBe(true);
    expect(execute).toHaveBeenCalledWith(chosen?.id);
    expect(input.value).toBe("");
  } finally {
    view.unmount();
  }
});
