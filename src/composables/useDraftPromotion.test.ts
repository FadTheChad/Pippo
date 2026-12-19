// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from "vitest";
import { useDraftPromotion } from "./useDraftPromotion";
import { useDrafts } from "./useDrafts";
import { chatContext, forgetContext, setContext } from "./useStudyState";

const { create, send, remove, tabs, promoteDraft } = vi.hoisted(() => ({
  create: vi.fn(),
  send: vi.fn(),
  remove: vi.fn(),
  tabs: { value: [{ kind: "draft", id: "t" }] },
  promoteDraft: vi.fn(),
}));
vi.mock("./useTabs", () => ({ useTabs: () => ({ tabs, promoteDraft }) }));
vi.mock("./useConversations", () => ({
  useConversations: () => ({ createConversation: create, remove }),
}));
vi.mock("./useChatSessions", () => ({
  useChatSessions: () => ({ retain: vi.fn(), release: vi.fn(), send }),
}));
const drafts = useDrafts();
const source = { library: { mode: "selected" as const, books: ["b"] } };
afterEach(() => {
  for (const key of ["new:t", "saved"]) {
    drafts.forget(key);
    forgetContext(key);
  }
  tabs.value = [{ kind: "draft", id: "t" }];
  vi.clearAllMocks();
});
it("keeps newer writing across a remount and only sends the original question once", async () => {
  const row = Promise.withResolvers<{ id: string }>();
  create.mockReturnValueOnce(row.promise);
  send.mockResolvedValueOnce(true);
  setContext("new:t", source);
  const first = useDraftPromotion(() => "t");
  const accepted = vi.fn();
  const pending = first.start("first", accepted);
  const reopened = useDraftPromotion(() => "t");
  drafts.set("new:t", "  second question ");
  await reopened.start("second question", accepted);
  row.resolve({ id: "saved" });
  await pending;
  expect(send.mock.calls).toEqual([["saved", "first"]]);
  expect(drafts.get("saved")).toBe("  second question ");
  expect(chatContext("saved")).toEqual(source);
  expect(reopened.starting.value).toBe(false);
});
it("restores the question and source when the initial send is refused", async () => {
  setContext("new:t", source);
  drafts.set("new:t", "question");
  create.mockResolvedValueOnce({ id: "saved" });
  send.mockResolvedValueOnce(false);
  await useDraftPromotion(() => "t").start("question", vi.fn());
  expect(drafts.get("new:t")).toBe("question");
  expect(chatContext("new:t")).toEqual(source);
  expect(remove).toHaveBeenCalledWith("saved");
  expect(promoteDraft).not.toHaveBeenCalled();
});
it("does not send after the user explicitly closed a draft during creation", async () => {
  create.mockResolvedValueOnce({ id: "saved" });
  const pending = useDraftPromotion(() => "t").start("question", vi.fn());
  tabs.value = [];
  await pending;
  expect(send).not.toHaveBeenCalled();
  expect(remove).toHaveBeenCalledWith("saved");
});
