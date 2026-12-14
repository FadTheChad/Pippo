// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { commands, type NoteDto } from "../../../bindings";
import BookNoteView from "./BookNoteView.vue";

vi.mock("../../../bindings", () => ({ commands: { saveNote: vi.fn() } }));
vi.mock("../../AppMarkdown.vue", () => ({ default: { template: "<div />" } }));
vi.mock("./NotePdfModal.vue", () => ({ default: { template: "<div />" } }));
const note = (id: string): NoteDto => ({
  id,
  title: id,
  content: `original ${id}`,
  status: "done",
  bookId: "b",
  model: null,
  error: null,
  updatedAt: 1,
  createdAt: 1,
  sectionIds: [],
  resumable: false,
});
const field = {
  props: ["modelValue"],
  template:
    '<textarea :value="modelValue" @input="$emit(\'update:modelValue\',$event.target.value)"/>',
};
it("preserves drafts across note changes and applies a deferred save to the submitted note", async () => {
  let done!: () => void;
  vi.mocked(commands.saveNote).mockImplementation(
    () =>
      new Promise((resolve) => {
        done = () => resolve({ status: "ok", data: null });
      }),
  );
  const w = mount(BookNoteView, {
    props: { note: note("A") },
    global: {
      stubs: {
        UButton: { props: ["label"], template: "<button>{{label}}</button>" },
        UTextarea: field,
        UInput: field,
        UDropdownMenu: true,
        DeleteConfirmModal: true,
        UAlert: true,
        UModal: true,
        UProgress: true,
        UChatReasoning: true,
        UChatShimmer: true,
      },
    },
  });
  async function click(label: string) {
    const btn = w.findAll("button").find((b) => b.text() === label);
    if (!btn) throw new Error(`Missing ${label}`);
    await btn.trigger("click");
  }
  await click("Edit");
  await w.get('[aria-label="Note Markdown"]').setValue("draft A");
  await w.setProps({ note: note("B") });
  await w.setProps({ note: note("A") });
  expect(w.get('textarea[aria-label="Note Markdown"]').element).toHaveProperty(
    "value",
    "draft A",
  );
  await click("Save");
  await w.setProps({ note: note("B") });
  done();
  await flushPromises();
  expect(w.emitted("saved")).toEqual([["A", "A", "draft A"]]);
  w.unmount();
});
