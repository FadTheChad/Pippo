import { describe, expect, it, vi } from "vitest";
import { nextTick, watch } from "vue";
import type { NoteEvent } from "../bindings";
import { commands } from "../bindings";
import { notifyError } from "../lib/notify";
import { useNoteJobs } from "./useNoteJobs";
import { readerState } from "./useStudyState";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({
  commands: {
    generateNote: vi.fn(),
    cancelNote: vi.fn().mockResolvedValue(undefined),
    getNote: vi.fn(),
    recoverNote: vi.fn(),
  },
}));
vi.mock("./useChatModel", () => ({
  useDefaultModel: () => ({
    defaultModel: { value: { providerId: "p", model: "m" } },
  }),
}));
vi.mock("../lib/notify", () => ({ notifyError: vi.fn(), notify: vi.fn() }));

describe("note job reconciliation", () => {
  it.each(["done", "cancelled", "error"] as const)(
    "publishes bursts in order and keeps the final pending text on %s",
    (terminal) => {
      vi.useFakeTimers();
      let event!: (e: NoteEvent) => void;
      let finish!: () => void;
      vi.mocked(commands.generateNote).mockImplementation((_r, ch) => {
        event = (e) => ch.onmessage(e);
        return new Promise((resolve) => {
          finish = () => resolve({ status: "ok", data: null });
        });
      });
      const jobs = useNoteJobs();
      const id = jobs.start("burst", []);
      const job = id && jobs.job(id);
      if (!job) throw new Error("Expected note job");
      const published = vi.fn();
      const unwatch = watch(() => job.content, published, { flush: "sync" });
      try {
        for (let i = 0; i < 20; i++)
          event({ event: "reasoningDelta", text: "think " });
        vi.advanceTimersByTime(100);
        expect(job.reasoning).toBe("think ".repeat(20));
        event({ event: "reasoningDelta", text: "hidden tail" });
        for (const text of ["first ", "😀", " part"])
          event({ event: "textDelta", text });
        vi.advanceTimersByTime(100);
        expect(job.reasoning).toBe("");
        expect(job.content).toBe("first 😀 part");
        expect(published).toHaveBeenCalledTimes(1);
        event({ event: "textDelta", text: ".\n\n" });
        event({
          event: "sectionStarted",
          sectionId: "second",
          title: "Second",
          index: 1,
          total: 2,
        });
        expect(job).toMatchObject({
          phase: "waiting",
          content: "first 😀 part.\n\n",
        });
        event({ event: "textDelta", text: "pending" });
        if (terminal === "cancelled") {
          jobs.stop(job.id);
          expect(commands.cancelNote).toHaveBeenCalledWith(job.requestId);
        }
        event(
          terminal === "error"
            ? { event: "error", kind: "provider", message: "offline" }
            : { event: terminal },
        );
        event({ event: "textDelta", text: "late" });
        vi.advanceTimersByTime(1000);
        expect(job.content).toBe("first 😀 part.\n\npending");
        expect(job.status).toBe(terminal === "error" ? "failed" : terminal);
      } finally {
        unwatch();
        jobs.discardBook("burst");
        finish();
        vi.useRealTimers();
      }
    },
  );
  it("locks edits until terminal confirmation and publishes the persisted note once", async () => {
    let event!: (e: NoteEvent) => void, finish!: () => void;
    vi.mocked(commands.generateNote).mockImplementation((_r, ch) => {
      event = (e) => ch.onmessage(e);
      return new Promise((resolve) => {
        finish = () => resolve({ status: "ok", data: null });
      });
    });
    const jobs = useNoteJobs();
    const published = vi.fn();
    const { off: unsubscribe } = jobs.onFinished(published);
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
  it("shows a continuation failure even when viewing an older cancelled snapshot", async () => {
    const jobs = useNoteJobs();
    const note = {
      id: "old",
      bookId: "book",
      title: "Notes",
      content: "partial",
      status: "cancelled" as const,
      error: null,
      createdAt: 1,
      updatedAt: 1,
      sectionIds: [],
      model: { providerId: "missing", model: "old" },
      resumable: true,
    };
    jobs.setViewed(note.id);
    vi.mocked(commands.generateNote).mockImplementationOnce(
      async (_request, channel) => {
        const error = {
          kind: "notFound" as const,
          message: "Original provider missing",
        };
        channel.onmessage({ event: "error", ...error });
        return { status: "error", error };
      },
    );
    vi.mocked(commands.getNote).mockResolvedValueOnce({
      status: "ok",
      data: note,
    });
    jobs.start(note.bookId, [], undefined, note);
    await vi.waitFor(() => expect(jobs.job(note.id)).toBeUndefined());
    jobs.setViewed(null);
    expect(notifyError).toHaveBeenCalledWith(
      "Could not make notes",
      expect.stringContaining("Original provider missing"),
    );
  });
  it("shows the previous unfinished part through replay and stops before acknowledgement", async () => {
    const jobs = useNoteJobs();
    const previous = {
      id: "resume",
      bookId: "again",
      title: "Notes",
      status: "cancelled" as const,
      content: "first + unfinished",
      model: { providerId: "p", model: "m" },
      error: null,
      sectionIds: [],
      resumable: true,
      createdAt: 1,
      updatedAt: 1,
    };
    let emit!: (event: NoteEvent) => void;
    const pending = Promise.withResolvers<{ status: "ok"; data: null }>();
    vi.mocked(commands.generateNote).mockImplementationOnce((_r, ch) => {
      emit = (e) => ch.onmessage(e);
      return pending.promise;
    });
    vi.mocked(commands.getNote).mockResolvedValueOnce({
      status: "ok",
      data: previous,
    });
    jobs.start(previous.bookId, [], undefined, previous);
    const job = jobs.job(previous.id);
    jobs.stop(previous.id);
    emit({ event: "started", noteId: previous.id, title: previous.title });
    emit({ event: "textDelta", text: "first" });
    emit({
      event: "sectionStarted",
      sectionId: "s",
      title: "Next",
      index: 1,
      total: 2,
    });
    expect(job?.content).toBe(previous.content);
    expect(
      vi
        .mocked(commands.cancelNote)
        .mock.calls.filter(([id]) => id === job?.requestId),
    ).toHaveLength(2);
    emit({ event: "cancelled" });
    pending.resolve({ status: "ok", data: null });
    await vi.waitFor(() => expect(jobs.job(previous.id)).toBeUndefined());
    expect(job?.content).toBe(previous.content);
  });

  it("keeps streamed Markdown available until a failed final write is recovered", async () => {
    const jobs = useNoteJobs();
    const reader = readerState("lost");
    reader.instructions = "Use examples";
    const note = {
      id: "lost-note",
      bookId: "lost",
      title: "Examples",
      content: "",
      status: "generating" as const,
      sectionIds: [],
      model: null,
      error: null,
      createdAt: 1,
      updatedAt: 1,
      resumable: false,
    };
    let emit!: (event: NoteEvent) => void;
    const failure = { kind: "database" as const, message: "disk full" };
    vi.mocked(commands.generateNote).mockImplementationOnce(
      async (request, ch) => {
        note.id = request.noteId;
        emit = (e) => ch.onmessage(e);
        return { status: "error", error: failure };
      },
    );
    vi.mocked(commands.getNote).mockResolvedValueOnce({
      status: "ok",
      data: note,
    });
    jobs.start(note.bookId, [], reader.instructions);
    await nextTick();
    emit({ event: "started", noteId: note.id, title: note.title });
    emit({ event: "textDelta", text: "**kept**" });
    emit({ event: "error", ...failure });
    await vi.waitFor(() =>
      expect(jobs.job(note.id)).toMatchObject({
        unsaved: true,
        status: "failed",
        content: "**kept**",
      }),
    );
    expect(reader.instructions).toBe("Use examples");
    vi.mocked(commands.recoverNote)
      .mockResolvedValueOnce({
        status: "error",
        error: { kind: "database", message: "disk full" },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: { ...note, status: "done", content: "**kept**" },
      });
    expect(await jobs.retryLoad(note.id)).toBe(false);
    expect(jobs.job(note.id)?.content).toBe("**kept**");
    reader.instructions = "New task";
    expect(await jobs.retryLoad(note.id)).toBe(true);
    expect(commands.recoverNote).toHaveBeenCalledWith(note.id, "**kept**");
    expect(jobs.job(note.id)).toBeUndefined();
    expect(reader.instructions).toBe("New task");
  });

  it("removes a placeholder when generation fails before insertion", async () => {
    const error = { kind: "notFound" as const, message: "provider" };
    vi.mocked(commands.generateNote).mockImplementationOnce(
      async (_request, channel) => {
        channel.onmessage({ event: "error", ...error });
        return { status: "error", error };
      },
    );
    vi.mocked(commands.getNote).mockResolvedValue({ status: "error", error });
    const jobs = useNoteJobs();
    const id = jobs.start("b", []);
    if (!id) throw new Error("Expected failed job placeholder");
    await nextTick();
    await vi.waitFor(() => expect(jobs.job(id)).toBeUndefined());
  });
});
