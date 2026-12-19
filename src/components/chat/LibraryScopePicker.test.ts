// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { ref } from "vue";
import {
  chatContext,
  forgetContext,
  setContext,
} from "../../composables/useStudyState";
import LibraryScopePicker from "./LibraryScopePicker.vue";

vi.mock("../../composables/useLibrary", () => ({
  useLibrary: () => ({
    books: ref([
      { id: "a", title: "First" },
      { id: "b", title: "Second" },
    ]),
  }),
}));

it("keeps an attached source only while its book remains accessible", async () => {
  const contextId = "new:scope";
  const attachment = {
    bookId: "a",
    label: "Intro",
    source: { kind: "section", id: "s" },
  } as const;
  setContext(contextId, {
    library: { mode: "selected", books: ["a"] },
    attachment,
  });
  const w = mount(LibraryScopePicker, {
    props: { contextId },
    global: {
      stubs: {
        UButton: true,
        UDropdownMenu: {
          props: ["items"],
          template: `<div><slot/><button v-for="item in items.flat()" :key="item.label" @click="item.onSelect($event)">{{item.label}}</button></div>`,
        },
      },
    },
  });
  async function choose(label: string) {
    const button = w.findAll("button").find((b) => b.text() === label);
    if (!button) throw new Error(`Missing ${label}`);
    await button.trigger("click");
    return chatContext(contextId);
  }
  try {
    expect(await choose("Second")).toEqual({
      library: { mode: "selected", books: ["a", "b"] },
      attachment,
    });
    expect(await choose("All books")).toEqual({
      library: { mode: "all" },
      attachment,
    });
    expect(await choose("Second")).toEqual({
      library: { mode: "selected", books: ["b"] },
    });
    expect(await choose("Second")).toEqual({ library: { mode: "off" } });
    setContext(contextId, { library: { mode: "all" }, attachment });
    expect(await choose("Library off")).toEqual({ library: { mode: "off" } });
  } finally {
    w.unmount();
    forgetContext(contextId);
  }
});
