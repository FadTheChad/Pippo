// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it } from "vitest";
import BookSectionTree from "./BookSectionTree.vue";

it("Enter opens the section while Space is available to toggle inclusion", () => {
  const section = {
    id: "s",
    title: "Intro",
    position: 0,
    parentId: null,
    depth: 0,
    startPage: 4,
    endPage: 9,
    charCount: 20,
  };
  const w = mount(BookSectionTree, {
    props: {
      sections: [section],
      selection: { wholeBook: false, sectionIds: [] },
    },
    global: {
      stubs: {
        UTree: { name: "Tree", emits: ["select"], template: "<div />" },
        UCheckbox: true,
      },
    },
  });
  const tree = w.getComponent({ name: "Tree" });
  function key(key: string) {
    const event = new CustomEvent("select", {
      cancelable: true,
      detail: {
        originalEvent: new KeyboardEvent("keydown", { key }),
        value: { id: "s" },
      },
    });
    tree.vm.$emit("select", event);
    return event.defaultPrevented;
  }
  expect(key("Enter")).toBe(true);
  expect(key(" ")).toBe(false);
  expect(w.emitted("read")).toEqual([["s"]]);
  w.unmount();
});
