// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it } from "vitest";
import InlineRename from "./InlineRename.vue";

it("keeps the rename open through composition and commits only once on Enter and blur", async () => {
  const w = mount(InlineRename, {
    props: { modelValue: "old" },
    global: {
      stubs: {
        UInput: {
          template: `<input @input="$emit('update:modelValue',$event.target.value)"/>`,
        },
      },
    },
  });
  const input = w.get("input");
  await input.trigger("keydown", { key: "Enter", isComposing: true });
  await input.trigger("keydown", { key: "Escape", isComposing: true });
  expect(w.emitted("commit")).toBeUndefined();
  expect(w.emitted("cancel")).toBeUndefined();
  await input.setValue("潮汐");
  await input.trigger("keydown", { key: "Enter" });
  await input.trigger("blur");
  expect(w.emitted("commit")).toEqual([["潮汐"]]);
  w.unmount();
});
