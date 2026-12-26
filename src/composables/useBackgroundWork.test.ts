import { beforeEach, expect, it, vi } from "vitest";
import { ref } from "vue";
import { useBackgroundWork } from "./useBackgroundWork";
import type { Tab } from "./useTabs";

const activeTab = ref<Tab>();
const waiting = ref(new Set<string>());
const noteId = ref<string | null>(null);
const stopping = ref(false);
const reconciling = ref(false);
const noteStopping = ref(false);
const notePhase = ref("thinking");
const replyStatus = ref("streaming");
const replyPart = ref("text");
const openSource = vi.fn();
const select = vi.fn();
const openLibrary = vi.fn();

vi.mock("./useTabs", () => ({ useTabs: () => ({ activeTab, openLibrary }) }));
vi.mock("./useChatSessions", () => ({
  useChatSessions: () => ({
    peek: (id: string) =>
      id === "streaming" || id === "reply"
        ? {
            locked: { value: true },
            busy: { value: !reconciling.value },
            stopping,
            reconciling,
            status: replyStatus,
            messages: {
              value: [
                {
                  role: "assistant",
                  parts: [{ type: replyPart.value, state: "streaming" }],
                },
              ],
            },
          }
        : undefined,
  }),
}));
vi.mock("./useConversations", () => ({
  useConversations: () => ({
    conversations: {
      value: ["active", "reply", "paused", "streaming", "idle"].map((id) => ({
        id,
        title: id,
      })),
    },
    select,
  }),
}));
vi.mock("./useNoteJobs", () => ({
  useNoteJobs: () => ({
    active: {
      value: [
        {
          id: "note",
          bookId: "book",
          title: "Outline",
          get phase() {
            return notePhase.value;
          },
          get stopping() {
            return noteStopping.value;
          },
          progress: { index: 1, total: 5 },
        },
      ],
    },
  }),
}));
vi.mock("./useLibrary", () => ({
  useLibrary: () => ({
    importing: { value: [{ id: 1, fileName: "Guide.pdf", status: "Queued" }] },
  }),
}));
vi.mock("./useProject", () => ({
  hasPendingReview: (id: string) => waiting.value.has(id),
}));
vi.mock("./useStudyNavigation", () => ({
  useStudyNavigation: () => ({ openSource }),
}));
vi.mock("./useStudyState", () => ({
  readerState: () => ({ noteId: noteId.value }),
}));

beforeEach(() => {
  activeTab.value = { kind: "chat", id: "tab-1", conversationId: "active" };
  waiting.value = new Set(["active", "paused", "streaming"]);
  noteId.value = null;
  stopping.value = false;
  reconciling.value = false;
  noteStopping.value = false;
  notePhase.value = "thinking";
  replyStatus.value = "streaming";
  replyPart.value = "text";
  vi.clearAllMocks();
});

it("prioritizes paused chats and counts a streaming review once, even without an open tab", async () => {
  const { background } = useBackgroundWork();
  expect(background.value.map(({ label, status }) => [label, status])).toEqual([
    ["paused", "Review needed"],
    ["streaming", "Review needed"],
    ["reply", "Responding"],
    ["Outline", "Thinking · 2 of 5"],
    ["Guide.pdf", "Queued"],
  ]);
  await background.value[0].open();
  expect(select).toHaveBeenCalledWith("paused", { newTab: true });
  await background.value[4].open();
  expect(openLibrary).toHaveBeenCalledWith({ newTab: true });
  waiting.value.delete("streaming");
  expect(
    background.value.find((task) => task.label === "streaming")?.status,
  ).toBe("Responding");
});

it("keeps note work reachable while viewing the same book's source or another note", async () => {
  activeTab.value = { kind: "book", id: "tab-2", bookId: "book" };
  const { activeNote, background, current } = useBackgroundWork();
  const task = background.value.find((item) => item.label === "Outline");
  expect(activeNote.value).toBeUndefined();
  await task?.open();
  expect(openSource).toHaveBeenCalledWith("book", null, null, "note");
  noteId.value = "note";
  expect(activeNote.value?.title).toBe("Outline");
  expect(current.value).toBe("Thinking · 2 of 5");
  notePhase.value = "writing";
  expect(current.value).toBe("Writing notes · 2 of 5");
  noteStopping.value = true;
  expect(current.value).toBe("Stopping…");
  expect(background.value.some((item) => item.label === "Outline")).toBe(false);
  noteId.value = "other";
  expect(
    background.value.find((item) => item.label === "Outline")?.status,
  ).toBe("Stopping…");
});

it("keeps a stopped reply visible through reconciliation, even after switching away", () => {
  activeTab.value = { kind: "chat", id: "tab-2", conversationId: "reply" };
  const { current, background } = useBackgroundWork();
  replyStatus.value = "submitted";
  expect(current.value).toBe("Connecting…");
  replyStatus.value = "streaming";
  replyPart.value = "reasoning";
  expect(current.value).toBe("Thinking…");
  replyPart.value = "text";
  expect(current.value).toBe("Writing…");
  waiting.value.add("reply");
  expect(current.value).toBe("Review needed");
  stopping.value = true;
  expect(current.value).toBe("Stopping…");
  waiting.value.delete("reply");
  reconciling.value = true;
  stopping.value = false;
  expect(current.value).toBe("Finishing…");
  activeTab.value = { kind: "library", id: "tab-3" };
  expect(background.value.find((item) => item.label === "reply")?.status).toBe(
    "Finishing…",
  );
});
