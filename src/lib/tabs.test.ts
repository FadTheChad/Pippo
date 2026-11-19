import { describe, expect, it } from "vitest";
import {
  addBook,
  addChat,
  addLibrary,
  applyTarget,
  closeOthers,
  closeTab,
  closeToRight,
  cycle,
  DASHBOARD_ID,
  initialState,
  jumpIndex,
  moveTab,
  openBook,
  openChat,
  openDraft,
  openLibrary,
  promoteDraft,
  restore,
  serialize,
  type TabState,
  targetOf,
} from "./tabs";

function ids() {
  let n = 0;
  return () => `t${++n}`;
}

const chats = (s: TabState) =>
  s.tabs.map((t) => {
    if (t.kind === "chat") return t.conversationId;
    if (t.kind === "draft") return "+";
    if (t.kind === "library") return "L";
    if (t.kind === "book") return `b:${t.bookId}`;
    return "*";
  });

describe("tabs", () => {
  it("opens from the dashboard in a new tab, then replaces the chat tab", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    expect(chats(s)).toEqual(["*", "a"]);
    expect(s.activeTabId).toBe("t1");
    s = openChat(s, "b", id);
    expect(chats(s)).toEqual(["*", "b"]);
    expect(s.activeTabId).toBe("t1");
  });

  it("focuses an open chat and opens new tabs next to the active one", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    s = { ...s, activeTabId: "t1" };
    s = openChat(s, "c", id, { newTab: true });
    expect(chats(s)).toEqual(["*", "a", "c", "b"]);
    s = openChat(s, "b", id, { newTab: true });
    expect(s.activeTabId).toBe("t2");
    expect(s.tabs).toHaveLength(4);
  });

  it("adds background tabs without changing focus", () => {
    const id = ids();
    const s = addChat(initialState(), "a", id);
    expect(chats(s)).toEqual(["*", "a"]);
    expect(s.activeTabId).toBe(DASHBOARD_ID);
    expect(addChat(s, "a", id)).toBe(s);
  });

  it("maps routes to targets", () => {
    expect(targetOf("/c/x", { id: "x" })).toEqual({ kind: "chat", id: "x" });
    expect(targetOf("/", {})).toEqual({ kind: "dashboard" });
    const s = applyTarget(initialState(), { kind: "chat", id: "x" }, ids());
    expect(applyTarget(s, { kind: "dashboard" }, ids()).activeTabId).toBe(
      DASHBOARD_ID,
    );
  });

  it("closes to the right neighbour, else the left, never the dashboard", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    s = openChat(s, "c", id, { newTab: true });
    s = { ...s, activeTabId: "t2" };
    s = closeTab(s, "t2");
    expect(s.activeTabId).toBe("t3");
    s = closeTab(s, "t3");
    expect(s.activeTabId).toBe("t1");
    s = closeTab(s, "t1");
    expect(s.activeTabId).toBe(DASHBOARD_ID);
    expect(closeTab(s, DASHBOARD_ID)).toBe(s);
  });

  it("keeps the dashboard first when moving", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    expect(chats({ ...s, tabs: moveTab(s.tabs, 2, 0) })).toEqual([
      "*",
      "b",
      "a",
    ]);
    expect(moveTab(s.tabs, 0, 2)).toBe(s.tabs);
  });

  it("jumps and cycles", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    expect(jumpIndex(s.tabs, 9)).toBe(2);
    expect(jumpIndex(s.tabs, 2)).toBe(1);
    expect(jumpIndex(s.tabs, 5)).toBe(2);
    expect(cycle(s, 1)).toBe(DASHBOARD_ID);
    expect(cycle(s, -1)).toBe("t1");
  });

  it("opens drafts: new tab from the dashboard, replaces a chat, keeps a draft", () => {
    const id = ids();
    let s = openDraft(initialState(), id);
    expect(chats(s)).toEqual(["*", "+"]);
    expect(s.activeTabId).toBe("t1");
    expect(openDraft(s, id)).toBe(s);
    s = openChat(s, "a", id);
    expect(chats(s)).toEqual(["*", "a"]);
    expect(s.activeTabId).toBe("t1");
    s = openDraft(s, id);
    expect(chats(s)).toEqual(["*", "+"]);
    expect(s.activeTabId).toBe("t1");
    s = openDraft(s, id, { newTab: true });
    expect(chats(s)).toEqual(["*", "+", "+"]);
    expect(s.activeTabId).toBe("t2");
  });

  it("promotes a draft to its chat in the same tab", () => {
    const id = ids();
    let s = openDraft(initialState(), id);
    s = openDraft(s, id, { newTab: true });
    s = promoteDraft(s, "t1", "a");
    expect(chats(s)).toEqual(["*", "a", "+"]);
    expect(s.activeTabId).toBe("t2");
    expect(promoteDraft(s, "t1", "b")).toBe(s);
    expect(promoteDraft(s, "gone", "b")).toBe(s);
    // The route then focuses the promoted tab instead of opening another.
    s = applyTarget(s, { kind: "chat", id: "a" }, id);
    expect(s.activeTabId).toBe("t1");
    expect(s.tabs).toHaveLength(3);
  });

  it("maps draft routes and history back to drafts", () => {
    expect(targetOf("/new/t1", { draftId: "t1" })).toEqual({
      kind: "draft",
      id: "t1",
    });
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = applyTarget(s, { kind: "draft", id: "t1" }, id);
    expect(chats(s)).toEqual(["*", "+"]);
    s = applyTarget(s, { kind: "dashboard" }, id);
    s = applyTarget(s, { kind: "draft", id: "old" }, id);
    expect(chats(s)).toEqual(["*", "+", "+"]);
    expect(s.activeTabId).toBe("old");
  });

  it("closes other tabs and tabs to the right", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openDraft(s, id, { newTab: true });
    s = openChat(s, "c", id, { newTab: true });
    expect(chats(s)).toEqual(["*", "a", "+", "c"]);
    const others = closeOthers(s, "t2");
    expect(chats(others)).toEqual(["*", "+"]);
    expect(others.activeTabId).toBe("t2");
    const right = closeToRight(s, "t1");
    expect(chats(right)).toEqual(["*", "a"]);
    expect(right.activeTabId).toBe("t1");
    const kept = closeToRight({ ...s, activeTabId: "t1" }, "t2");
    expect(chats(kept)).toEqual(["*", "a", "+"]);
    expect(kept.activeTabId).toBe("t1");
    const all = closeOthers({ ...s, activeTabId: DASHBOARD_ID }, DASHBOARD_ID);
    expect(chats(all)).toEqual(["*"]);
    expect(closeToRight(s, "t3")).toBe(s);
  });

  it("saves chats, books and the library; an active draft saves the dashboard", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openDraft(s, id, { newTab: true });
    s = openChat(s, "b", id, { newTab: true });
    s = openLibrary(s, id, { newTab: true });
    s = openBook(s, "x", id, { newTab: true });
    expect(serialize(s)).toEqual({
      tabs: [
        { kind: "chat", id: "a" },
        { kind: "chat", id: "b" },
        { kind: "library" },
        { kind: "book", id: "x" },
      ],
      active: 4,
    });
    expect(serialize({ ...s, activeTabId: "t2" }).active).toBe(0);
  });

  it("restores saved tabs, dropping missing chats and books and duplicates", () => {
    const all = { chat: () => true, book: () => true };
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openBook(s, "x", id, { newTab: true });
    s = openLibrary(s, id, { newTab: true });
    s = { ...s, activeTabId: "t2" };
    const back = restore(serialize(s), all, ids());
    expect(chats(back)).toEqual(["*", "a", "b:x", "L"]);
    expect(back.activeTabId).toBe("t2");
    const dropped = restore(
      {
        tabs: [
          { kind: "chat", id: "a" },
          { kind: "chat", id: "a" },
          { kind: "book", id: "gone" },
          { kind: "library" },
          { kind: "library" },
          { kind: "chat", id: "b" },
        ],
        active: 3,
      },
      { chat: (c) => c === "a", book: () => false },
      ids(),
    );
    expect(chats(dropped)).toEqual(["*", "a", "L"]);
    expect(dropped.activeTabId).toBe(DASHBOARD_ID);
    expect(chats(restore("junk", all, ids()))).toEqual(["*"]);
  });

  it("restores the older chats-only shape", () => {
    const all = { chat: () => true, book: () => true };
    const back = restore({ chats: ["a", "b"], active: 2 }, all, ids());
    expect(chats(back)).toEqual(["*", "a", "b"]);
    expect(back.activeTabId).toBe("t2");
  });

  it("maps library and book routes", () => {
    expect(targetOf("/library", {})).toEqual({ kind: "library" });
    expect(targetOf("/books/x", { id: "x" })).toEqual({
      kind: "book",
      id: "x",
    });
  });

  it("opens the library once, replacing the active page unless from the dashboard", () => {
    const id = ids();
    let s = openLibrary(initialState(), id);
    expect(chats(s)).toEqual(["*", "L"]);
    expect(openLibrary(s, id, { newTab: true }).tabs).toBe(s.tabs);
    s = openChat(s, "a", id, { newTab: true });
    s = applyTarget(s, { kind: "library" }, id);
    expect(s.activeTabId).toBe("t1");
    expect(s.tabs).toHaveLength(3);
    s = closeTab(s, "t1");
    s = openLibrary(s, id);
    expect(chats(s)).toEqual(["*", "L"]);
    expect(s.activeTabId).toBe("t2");
  });

  it("opens books browser-style", () => {
    const id = ids();
    let s = openLibrary(initialState(), id);
    // From the library, a book takes over its tab.
    s = openBook(s, "x", id);
    expect(chats(s)).toEqual(["*", "b:x"]);
    expect(s.activeTabId).toBe("t1");
    s = openBook(s, "y", id, { newTab: true });
    expect(chats(s)).toEqual(["*", "b:x", "b:y"]);
    s = openBook(s, "x", id);
    expect(s.activeTabId).toBe("t1");
    s = applyTarget(s, { kind: "dashboard" }, id);
    s = applyTarget(s, { kind: "book", id: "z" }, id);
    expect(chats(s)).toEqual(["*", "b:z", "b:x", "b:y"]);
    const bg = addBook(s, "w", id);
    expect(bg.activeTabId).toBe(s.activeTabId);
    expect(addBook(bg, "w", id)).toBe(bg);
    expect(addLibrary(bg, id).tabs).toHaveLength(6);
    // History back to a draft whose tab now shows a book.
    s = applyTarget(s, { kind: "draft", id: "t1" }, id);
    expect(chats(s)).toEqual(["*", "b:z", "+", "b:y"]);
    expect(s.activeTabId).toBe("t1");
  });
});
