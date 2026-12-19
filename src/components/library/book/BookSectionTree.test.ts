// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import BookSectionTree from "./BookSectionTree.vue";

const ask = vi.fn();
vi.mock("../../../lib/notify", () => ({
  notify: vi.fn(),
  notifyError: vi.fn(),
}));
afterEach(() => {
  vi.restoreAllMocks();
});
vi.mock("../../../composables/useStudyNavigation", () => ({
  useStudyNavigation: () => ({ ask }),
}));
vi.mock("../../../composables/useLibrary", () => ({
  useLibrary: () => ({ books: { value: [{ id: "b", title: "Algebra" }] } }),
}));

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
      bookId: "b",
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

it("targets the keyboard menu's section without changing the reader or following the active row", async () => {
  const write = vi
    .spyOn(navigator.clipboard, "writeText")
    .mockResolvedValue(undefined);
  const sections = ["Intro", "Examples", "Proof"].map((title, position) => ({
    id: String(position),
    title,
    position,
    depth: position,
    parentId: position ? String(position - 1) : null,
    startPage: 4,
    endPage: 9,
    charCount: 20,
  }));
  const w = mount(BookSectionTree, {
    props: {
      bookId: "b",
      sections,
      activeSectionId: "0",
      selection: { wholeBook: true, sectionIds: [] },
    },
    global: {
      stubs: {
        UTree: {
          props: ["items", "modelValue"],
          template: `<div><slot name="item-wrapper" :item="items[0].children[0].children[0]" :ui="{link: () => ''}" :selected="modelValue.some(i => i.id === '2')" /></div>`,
        },
        UCheckbox: {
          props: ["modelValue"],
          template: `<input type="checkbox" :checked="modelValue"/>`,
        },
        UButton: { template: "<button/>" },
        UContextMenu: {
          props: ["open", "items"],
          template: `<div><slot/><template v-if="open"><button v-for="item in items" :key="item.label" @click="item.onSelect()">{{ item.label }}</button></template></div>`,
        },
      },
    },
  });
  const row = w.get('[title="Proof"]');
  await row.trigger("keydown", { key: "F10", shiftKey: true });
  async function act(label: string) {
    const button = w.findAll("button").find((b) => b.text() === label);
    if (!button) throw new Error(`Missing ${label}`);
    await button.trigger("click");
  }
  await act("Ask about section");
  expect(ask).toHaveBeenCalledWith("b", "Proof", { kind: "section", id: "2" });
  await act("Copy reference");
  expect(write).toHaveBeenCalledWith("Algebra · Proof · pp. 4-9");
  await act("Select for notes");
  const selection = { wholeBook: false, sectionIds: ["2"] };
  expect(w.emitted("update:selection")).toEqual([[selection]]);
  expect(w.emitted("read")).toBeUndefined();
  await w.setProps({ selection, activeSectionId: "1" });
  expect(
    w.get<HTMLInputElement>('[aria-label="Include Proof"]').element.checked,
  ).toBe(true);
  w.unmount();
});
