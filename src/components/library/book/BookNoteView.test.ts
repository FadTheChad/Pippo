// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import { commands, type NoteDto } from "../../../bindings";
import {
  discardBookDrafts,
  hasNoteDraft,
  onNoteSaved,
} from "../../../composables/useNoteDraft";
import BookNoteView from "./BookNoteView.vue";

vi.mock("../../../bindings", () => ({ commands: { saveNote: vi.fn() } }));
vi.mock("../../AppMarkdown.vue", () => ({ default: { template: "<div />" } }));
vi.mock("./NotePdfModal.vue", () => ({ default: { template: "<div />" } }));
const note = (id: string): NoteDto => ({
  id,
  title: id,
  content: `original ${id} $x$`,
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
afterEach(() => {
  discardBookDrafts("b");
  vi.useRealTimers();
});

function deferredSave() {
  const { promise, resolve } = Promise.withResolvers<void>();
  vi.mocked(commands.saveNote).mockImplementationOnce(async (id) => {
    await promise;
    return {
      status: "ok",
      data: {
        id,
        bookId: "b",
        title: "Canonical",
        status: "done",
        updatedAt: 2,
      },
    };
  });
  return async () => {
    resolve();
    await flushPromises();
  };
}

function open(current = note("A"), startEditing = false) {
  const w = mount(BookNoteView, {
    props: { note: current, startEditing, continuable: current.resumable },
    global: {
      stubs: {
        UButton: { props: ["label"], template: "<button>{{label}}</button>" },
        UTextarea: field,
        UInput: field,
        UDropdownMenu: true,
        DeleteConfirmModal: true,
        UAlert: { props: ["title"], template: "<div>{{title}}</div>" },
        UModal: {
          props: ["open"],
          template: '<div v-if="open"><slot name="footer"/></div>',
        },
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
  const body = () => w.get('[aria-label="Note Markdown"]');
  return { w, click, body };
}

it("preserves drafts across note changes and applies a deferred save to the submitted note", async () => {
  const done = deferredSave();
  const saved = vi.fn();
  const { off } = onNoteSaved(saved);
  const { w, click, body } = open();
  await click("Edit");
  await body().setValue("draft A $x$");
  await w.setProps({ note: note("B") });
  await w.setProps({ note: note("A") });
  expect(body().element).toHaveProperty("value", "draft A $x$");
  await click("Save");
  await w.setProps({ note: note("B") });
  await click("Edit");
  await body().setValue("draft B $y$");
  await done();
  off();
  expect(saved).toHaveBeenCalledWith({
    note: expect.objectContaining({ id: "A", title: "Canonical" }),
    content: "draft A $x$",
  });
  expect(body().element).toHaveProperty("value", "draft B $y$");
  expect(localStorage.getItem("pippo:note-draft:A")).toBeNull();
  w.unmount();
});

it("doesn't discard newer edits when a previous save completes", async () => {
  const done = deferredSave();
  const { w, click, body } = open(note("A"), true);
  await body().setValue("first $x$");
  await click("Save");
  await w.setProps({ note: note("B") });
  await w.setProps({ note: note("A") });
  await body().setValue("second $x$");
  await done();
  expect(commands.saveNote).toHaveBeenLastCalledWith("A", "A", "first $x$");
  expect(w.text()).toContain("Unsaved changes");
  expect(body().element).toHaveProperty("value", "second $x$");
  w.unmount();
  expect(localStorage.getItem("pippo:note-draft:A")).toContain("second $x$");
});

it("clears a restored dirty marker when edits return to the saved text", async () => {
  const first = open(note("A"), true);
  expect(first.w.text()).toContain("Editing");
  await first.body().setValue("draft A $x$");
  expect(hasNoteDraft("A")).toBe(true);
  first.w.unmount();
  const back = open();
  expect(back.w.text()).toContain("Unsaved changes");
  await back.body().setValue(note("A").content);
  expect(back.w.text()).not.toContain("Unsaved changes");
  expect(hasNoteDraft("A")).toBe(false);
  back.w.unmount();
  expect(localStorage.getItem("pippo:note-draft:A")).toBeNull();
});

it("opens new notes directly, reports mode, and keeps generation read-only", async () => {
  const { w, click, body } = open(note("A"), true);
  expect(w.emitted("editing")).toEqual([[true]]);
  await w.setProps({ note: note("B") });
  expect(body().element).toHaveProperty("value", note("B").content);
  await click("Cancel");
  expect(w.emitted("editing")?.at(-1)).toEqual([false]);
  await w.setProps({ note: { ...note("C"), status: "generating" } });
  expect(w.find('[aria-label="Note title"]').exists()).toBe(false);
  w.unmount();
});

it("warns before saving interrupted notes and preserves untouched Markdown", async () => {
  const done = deferredSave();
  const interrupted: NoteDto = {
    ...note("A"),
    status: "cancelled",
    resumable: true,
    content: "$$x$$\r\n\r\n`x`  \r\n",
  };
  const { w, click } = open(interrupted);
  await click("Edit");
  expect(w.text()).toContain("prevent you from continuing");
  expect(w.text()).not.toContain("Continue notes");
  await w.get('[aria-label="Note title"]').setValue("Edited title");
  await click("Save");
  await done();
  expect(commands.saveNote).toHaveBeenLastCalledWith(
    "A",
    "Edited title",
    interrupted.content,
  );
  expect(w.emitted("editing")?.at(-1)).toEqual([false]);
  w.unmount();
});

it("warns about window-only drafts and clears the warning once recovery writes succeed", async () => {
  vi.useFakeTimers();
  const { w, body } = open(note("only-here"), true);
  const storage = localStorage;
  vi.stubGlobal("localStorage", {
    getItem: storage.getItem.bind(storage),
    removeItem: storage.removeItem.bind(storage),
    setItem: vi.fn(storage.setItem.bind(storage)).mockImplementationOnce(() => {
      throw new Error("Quota exceeded");
    }),
  });
  try {
    await body().setValue("Only here $x$");
    await vi.advanceTimersByTimeAsync(500);
    expect(w.text()).toContain("only available in this window");
    await body().setValue("Now durable $x$");
    await vi.advanceTimersByTimeAsync(500);
    expect(w.text()).not.toContain("only available in this window");
    expect(localStorage.getItem("pippo:note-draft:only-here")).toContain(
      "Now durable $x$",
    );
  } finally {
    vi.unstubAllGlobals();
    w.unmount();
  }
});

it("retries a failed save without losing edits", async () => {
  vi.mocked(commands.saveNote).mockRejectedValueOnce(new Error("Unavailable"));
  const { w, body, click } = open(note("retry"), true);
  await body().setValue("Recovered $5");
  await click("Save");
  await flushPromises();
  expect(w.text()).toContain("Could not save: Unavailable");
  expect(body().element).toHaveProperty("value", "Recovered $5");
  const finish = deferredSave();
  await click("Retry save");
  await finish();
  expect(commands.saveNote).toHaveBeenLastCalledWith(
    "retry",
    "retry",
    "Recovered $5",
  );
  expect(w.text()).not.toContain("Could not save");
  w.unmount();
});
it("debounces durable writes and flushes on navigation and pagehide", async () => {
  vi.useFakeTimers();
  const { w, body } = open(note("A"), true);
  await body().setValue("first");
  await body().setValue("latest");
  const key = "pippo:note-draft:A";
  expect(localStorage.getItem(key)).toBeNull();
  vi.advanceTimersByTime(500);
  expect(localStorage.getItem(key)).toContain("latest");
  await body().setValue("before leaving");
  await w.setProps({ note: note("B") });
  expect(localStorage.getItem(key)).toContain("before leaving");
  await body().setValue("last edit");
  window.dispatchEvent(new Event("pagehide"));
  expect(localStorage.getItem("pippo:note-draft:B")).toContain("last edit");
  w.unmount();
});

it("never resurrects discarded or deleted drafts from a pending timer", async () => {
  vi.useFakeTimers();
  const { w, click, body } = open(note("A"), true);
  await body().setValue("discard me");
  await click("Cancel");
  await click("Discard");
  vi.advanceTimersByTime(2500);
  expect(localStorage.getItem("pippo:note-draft:A")).toBeNull();
  await click("Edit");
  expect(body().element).toHaveProperty("value", note("A").content);
  await body().setValue("delete me");
  discardBookDrafts("b");
  w.unmount();
  vi.advanceTimersByTime(2500);
  expect(localStorage.getItem("pippo:note-draft:A")).toBeNull();
});
