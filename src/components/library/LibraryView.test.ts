// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { ref } from "vue";
import LibraryView from "./LibraryView.vue";

vi.mock("../../composables/useWindowState", () => ({
  useWindowState: () => ({ isTauri: false }),
}));
const books = [
  {
    id: "a",
    title: "Part 10",
    author: "Alice",
    fileName: "ten.pdf",
    updatedAt: null,
  },
  {
    id: "b",
    title: "Part 2",
    author: null,
    fileName: "chapter.pdf",
    updatedAt: null,
  },
];
vi.mock("../../composables/useLibrary", () => ({
  useLibrary: () => ({
    loaded: true,
    books: ref(books),
    importRows: ref([{ id: 1, fileName: "moving.pdf", status: "Queued" }]),
    rowKey: (id: string) => id,
  }),
}));

it("filters authors and filenames without losing queued imports or reordering shared recents", async () => {
  const w = mount(LibraryView, {
    global: {
      stubs: {
        UDashboardPanel: { template: `<div><slot name="body"/></div>` },
        UInput: {
          template: `<input @input="$emit('update:modelValue', $event.target.value)"/>`,
        },
        USelect: {
          props: ["items"],
          template: `<select @change="$emit('update:modelValue', $event.target.value)"><option v-for="item in items" :key="item">{{item}}</option></select>`,
        },
        UContextMenu: { template: "<div><slot/></div>" },
        UDropdownMenu: true,
        UButton: true,
        UIcon: true,
        USkeleton: true,
      },
    },
  });
  const titles = () =>
    w.findAll("li button").map((b) => b.get("[title]").text());
  await w.get("select").setValue("Title");
  expect(titles()).toEqual(["Part 2", "Part 10"]);
  await w.get("input").setValue(" ALICE ");
  expect(titles()).toEqual(["Part 10"]);
  expect(w.text()).toContain("moving.pdf");
  await w.get("input").setValue("chapter");
  expect(titles()).toEqual(["Part 2"]);
  await w.get("input").setValue("unknown");
  expect(w.text()).toContain("No matching books.");
  await w.get("input").trigger("keydown", { key: "Escape", isComposing: true });
  expect(titles()).toEqual([]);
  expect(w.text()).toContain("moving.pdf");
  await w.get("input").trigger("keydown", { key: "Escape" });
  await w.get("select").setValue("Recent");
  expect(titles()).toEqual(["Part 10", "Part 2"]);
  w.unmount();
});
