// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import { effectScope, nextTick, ref } from "vue";
import {
  commands,
  type NoteDto_Serialize,
  type NoteSummary,
} from "../bindings";
import BookNotesList from "../components/library/book/BookNotesList.vue";
import { useBookNotes } from "./useBookNotes";
import { discardBookDrafts, useNoteDraft } from "./useNoteDraft";

const ask = vi.fn();
vi.mock("../bindings", () => ({
  commands: { listNotes: vi.fn(), getNote: vi.fn(), saveNote: vi.fn() },
}));
vi.mock("./useLibrary", () => ({
  useLibrary: () => ({ refreshNoteCount: vi.fn() }),
}));
vi.mock("./useStudyNavigation", () => ({
  useStudyNavigation: () => ({ ask }),
}));
vi.mock("./useNoteJobs", () => ({
  useNoteJobs: () => ({
    job: vi.fn(),
    setViewed: vi.fn(),
    all: { value: [] },
    onFinished: vi.fn(),
  }),
}));
vi.mock("../lib/notify", () => ({ notifyError: vi.fn() }));
vi.mock("../transport", () => ({ errorText: String }));

function summary(id: string): NoteSummary {
  return { id, bookId: "book", title: id, status: "done", updatedAt: 1 };
}
function note(id: string, content = "Saved content"): NoteDto_Serialize {
  return {
    ...summary(id),
    content,
    sectionIds: [],
    createdAt: 1,
    resumable: false,
    error: null,
    model: null,
  };
}
const menu = {
  props: ["items"],
  emits: ["update:open"],
  template: `<div><slot/><button v-for="item in items" :key="item.label" @click="item.onSelect()">{{item.label}}</button></div>`,
};
const scopes: ReturnType<typeof effectScope>[] = [];
function setup() {
  const selected = ref<string | null>(null);
  const scope = effectScope();
  scopes.push(scope);
  const reader = scope.run(() => useBookNotes("book", selected));
  if (!reader) throw new Error("Missing reader");
  return { ...reader, selected, scope };
}
afterEach(() => {
  for (const scope of scopes.splice(0)) scope.stop();
  discardBookDrafts("book");
  vi.resetAllMocks();
});

it.each(["UContextMenu", "UDropdownMenu"])(
  "%s only offers a nonempty saved note and rechecks on selection",
  async (name) => {
    const { noteActions, loadNotes, allNotes, scope } = setup();
    vi.mocked(commands.listNotes).mockResolvedValueOnce({
      status: "ok",
      data: [summary("A")],
    });
    await loadNotes();
    const list = mount(BookNotesList, {
      props: { noteActions, notes: allNotes.value },
      global: {
        stubs: {
          UContextMenu: { ...menu, name: "UContextMenu" },
          UDropdownMenu: { ...menu, name: "UDropdownMenu" },
          UButton: true,
        },
      },
    });
    try {
      const trigger = list.getComponent({ name });
      async function open(data: NoteDto_Serialize) {
        vi.mocked(commands.getNote).mockResolvedValueOnce({
          status: "ok",
          data,
        });
        trigger.vm.$emit("update:open", true);
        await flushPromises();
      }
      expect(commands.getNote).not.toHaveBeenCalled();
      await open(note("A", "  \n "));
      expect(trigger.text()).not.toContain("Ask about note");
      await open({ ...note("A"), status: "generating" });
      expect(trigger.text()).not.toContain("Ask about note");
      await open(note("A"));
      const action = trigger
        .findAll("button")
        .find((b) => b.text() === "Ask about note");
      if (!action) throw new Error("Missing Ask about note");
      await action.trigger("click");
      expect(ask).toHaveBeenCalledWith("book", "A", { kind: "note", id: "A" });
      ask.mockClear();
      scope.run(() => {
        const draft = useNoteDraft(() => note("A"));
        draft.start();
        draft.content.value = "different unsaved body";
      });
      await action.trigger("click");
      expect(ask).not.toHaveBeenCalled();
      expect(trigger.text()).not.toContain("Ask about note");
      expect(list.text()).toContain("Unsaved");
    } finally {
      list.unmount();
    }
  },
);

it("ignores a late menu check after the user moves to another note", async () => {
  const { noteActions, loadNotes, allNotes } = setup();
  vi.mocked(commands.listNotes).mockResolvedValueOnce({
    status: "ok",
    data: [summary("A"), summary("B")],
  });
  await loadNotes();
  const [a, b] = allNotes.value;
  if (!a || !b) throw new Error("Missing notes");
  const pending =
    Promise.withResolvers<Awaited<ReturnType<typeof commands.getNote>>>();
  vi.mocked(commands.getNote)
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValueOnce({ status: "ok", data: note("B") });
  const first = noteActions.checkMenu(a, true);
  await noteActions.checkMenu(b, true);
  pending.resolve({ status: "ok", data: note("A") });
  await first;
  noteActions.askNote("A");
  noteActions.askNote("B");
  expect(ask.mock.calls).toEqual([["book", "B", { kind: "note", id: "B" }]]);
});

it("keeps only the latest selection and excludes an unmodified open editor from both Ask actions", async () => {
  const { activeNote, selected, selectNote, editing, noteActions } = setup();
  const first =
    Promise.withResolvers<Awaited<ReturnType<typeof commands.getNote>>>();
  vi.mocked(commands.getNote)
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce({ status: "ok", data: note("B") });
  selected.value = "A";
  selectNote("B", true);
  await flushPromises();
  first.resolve({ status: "ok", data: note("A") });
  await flushPromises();
  expect(activeNote.value?.id).toBe("B");
  noteActions.askNote("B");
  editing.value = true;
  expect(noteActions.askable("B")).toBeNull();
  expect(ask).not.toHaveBeenCalled();
  selectNote("B");
  editing.value = false;
  noteActions.askNote("B");
  expect(ask).toHaveBeenCalledWith("book", "B", { kind: "note", id: "B" });
});

it("applies a background save even when its editor unmounts and the initial list arrives late", async () => {
  const { activeNote, selected, noteActions, loadNotes, allNotes } = setup();
  const initial =
    Promise.withResolvers<Awaited<ReturnType<typeof commands.listNotes>>>();
  vi.mocked(commands.listNotes).mockReturnValueOnce(initial.promise);
  const loading = loadNotes();
  vi.mocked(commands.getNote).mockResolvedValueOnce({
    status: "ok",
    data: note("A"),
  });
  selected.value = "A";
  await flushPromises();
  const editor = effectScope();
  const submitted = editor.run(() => {
    const draft = useNoteDraft(() => note("A"));
    draft.start();
    draft.content.value = "   ";
    vi.mocked(commands.saveNote).mockResolvedValueOnce({
      status: "ok",
      data: { ...summary("A"), title: "Renamed", updatedAt: 2 },
    });
    return draft.save();
  });
  editor.stop();
  noteActions.askNote("A");
  await submitted;
  initial.resolve({ status: "ok", data: [summary("A"), summary("B")] });
  await loading;
  await nextTick();
  expect(allNotes.value.map((n) => n.title)).toEqual(["Renamed", "B"]);
  expect(activeNote.value?.content).toBe("   ");
  noteActions.askNote("A");
  expect(ask).not.toHaveBeenCalled();
});
