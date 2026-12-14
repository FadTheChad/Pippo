import { describe, expect, it, vi } from "vitest";
import { nextTick, watch } from "vue";
import type { NoteEvent } from "../bindings";
import { commands } from "../bindings";
import { useNoteJobs } from "./useNoteJobs";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({
  commands: { generateNote: vi.fn(), cancelNote: vi.fn(), getNote: vi.fn() },
}));
vi.mock("./useChatModel", () => ({
  useDefaultModel: () => ({
    defaultModel: { value: { providerId: "p", model: "m" } },
  }),
}));
vi.mock("../lib/notify", () => ({ notifyError: vi.fn() }));

describe("note job reconciliation", () => {
  it("locks edits until terminal confirmation and publishes the persisted note once", async () => {
    let event!: (e: NoteEvent) => void, finish!: () => void;
    vi.mocked(commands.generateNote).mockImplementation((_r, ch) => {
      event = (e) => ch.onmessage(e);
      return new Promise((resolve) => {
        finish = () => resolve({ status: "ok", data: null });
      });
    });
    vi.mocked(commands.cancelNote).mockResolvedValue();
    const jobs = useNoteJobs();
    const published = vi.fn();
    const unsubscribe = watch(
      jobs.finished,
      (n) => {
        if (n) published(n);
      },
      { flush: "sync" },
    );
    const id = jobs.start("b", []);
    if (!id) throw new Error("Expected note job");
    event({ event: "started", noteId: id, title: "Notes" });
    jobs.stop(id);
    expect(jobs.job(id)).toMatchObject({
      stopping: true,
      status: "generating",
    });
    expect(jobs.start("b", [])).toBeNull();
    const note = {
      id,
      bookId: "b",
      title: "Notes",
      content: "saved",
      sectionIds: [],
      status: "done" as const,
      error: null,
      model: null,
      createdAt: 1,
      updatedAt: 1,
      resumable: false,
    };
    vi.mocked(commands.getNote).mockResolvedValue({ status: "ok", data: note });
    event({ event: "done" });
    finish();
    await vi.waitFor(() => expect(jobs.job(id)).toBeUndefined());
    expect(published).toHaveBeenCalledExactlyOnceWith(note);
    unsubscribe();
  });
  it("removes a placeholder when generation fails before insertion", async () => {
    const error = { kind: "notFound" as const, message: "provider" };
    vi.mocked(commands.generateNote).mockResolvedValue({
      status: "error",
      error,
    });
    vi.mocked(commands.getNote).mockResolvedValue({ status: "error", error });
    const jobs = useNoteJobs();
    const id = jobs.start("b", []);
    if (!id) throw new Error("Expected failed job placeholder");
    await nextTick();
    await vi.waitFor(() => expect(jobs.job(id)).toBeUndefined());
  });
});
