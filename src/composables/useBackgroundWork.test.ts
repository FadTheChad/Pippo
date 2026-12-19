import { beforeEach, expect, it, vi } from "vitest";
import { ref } from "vue";
import { useBackgroundWork } from "./useBackgroundWork";
import type { Tab } from "./useTabs";

const activeTab = ref<Tab>();
const waiting = ref(new Set<string>());
const noteId = ref<string | null>(null);
const openSource = vi.fn();
const select = vi.fn();
const openLibrary = vi.fn();

vi.mock("./useTabs", () => ({ useTabs: () => ({ activeTab, openLibrary }) }));
vi.mock("./useChatSessions", () => ({
  useChatSessions: () => ({
    isStreaming: (id: string) => id === "streaming" || id === "reply",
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
        { id: "note", bookId: "book", title: "Outline", phase: "thinking" },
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
  vi.clearAllMocks();
});

it("prioritizes paused chats and counts a streaming review once, even without an open tab", async () => {
  const { background } = useBackgroundWork();
  expect(background.value.map(({ label, status }) => [label, status])).toEqual([
    ["paused", "Awaiting review"],
    ["streaming", "Awaiting review"],
    ["reply", "Responding"],
    ["Outline", "Thinking"],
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
  const { activeNote, background } = useBackgroundWork();
  const task = background.value.find((item) => item.label === "Outline");
  expect(activeNote.value).toBeUndefined();
  await task?.open();
  expect(openSource).toHaveBeenCalledWith("book", null, null, "note");
  noteId.value = "note";
  expect(activeNote.value?.title).toBe("Outline");
  expect(background.value.some((item) => item.label === "Outline")).toBe(false);
  noteId.value = "other";
  expect(background.value.some((item) => item.label === "Outline")).toBe(true);
});
