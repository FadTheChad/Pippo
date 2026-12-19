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
  initialState,
  jumpIndex,
  moveTab,
  neighbour,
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
    return `b:${t.bookId}`;
  });

describe("tabs", () => {
  it("opens the first chat in a new tab, then replaces the chat tab", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    expect(chats(s)).toEqual(["a"]);
    expect(s.activeTabId).toBe("t1");
    s = openChat(s, "b", id);
    expect(chats(s)).toEqual(["b"]);
    expect(s.activeTabId).toBe("t1");
  });

  it("focuses an open chat and opens new tabs next to the active one", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    s = { ...s, activeTabId: "t1" };
    s = openChat(s, "c", id, { newTab: true });
    expect(chats(s)).toEqual(["a", "c", "b"]);
    s = openChat(s, "b", id, { newTab: true });
    expect(s.activeTabId).toBe("t2");
    expect(s.tabs).toHaveLength(3);
  });

  it("adds background tabs without changing focus", () => {
    const id = ids();
    const s = addChat(initialState(), "a", id);
    expect(chats(s)).toEqual(["a"]);
    expect(s.activeTabId).toBe("");
    expect(addChat(s, "a", id)).toBe(s);
  });

  it("maps routes to targets", () => {
    expect(targetOf("/c/x", { id: "x" })).toEqual({ kind: "chat", id: "x" });
    expect(targetOf("/", {})).toEqual({ kind: "home" });
  });

  it("opens home as an empty draft: new tab, or focus the active draft", () => {
    const id = ids();
    let s = applyTarget(initialState(), { kind: "home" }, id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("t1");
    expect(applyTarget(s, { kind: "home" }, id)).toBe(s);
    s = openChat(s, "a", id);
    s = applyTarget(s, { kind: "home" }, id);
    expect(chats(s)).toEqual(["a", "+"]);
    expect(s.activeTabId).toBe("t2");
    s = openLibrary(s, id, { newTab: true });
    s = applyTarget(s, { kind: "home" }, id);
    expect(chats(s)).toEqual(["a", "+", "L", "+"]);
    expect(s.activeTabId).toBe("t4");
  });

  it.each([
    targetOf("/c/a", { id: "a" }),
    targetOf("/books/b", { id: "b" }),
    targetOf("/library", {}),
    targetOf("/new/old", { draftId: "old" }),
  ])("preserves an occupied draft when navigating to $kind", (target) => {
    const id = ids();
    const draft = openDraft(initialState(), id);
    const opened = applyTarget(draft, target, id, true);
    expect(opened.tabs[0]).toEqual(draft.tabs[0]);
    expect(opened.tabs[1].kind).toBe(target.kind);
    expect(closeTab(opened, opened.activeTabId, id)).toEqual(draft);
  });

  it("closes to the right neighbour, else the left", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    s = openChat(s, "c", id, { newTab: true });
    s = { ...s, activeTabId: "t2" };
    s = closeTab(s, "t2", id);
    expect(chats(s)).toEqual(["a", "c"]);
    expect(s.activeTabId).toBe("t3");
    expect(closeTab(s, "t1", id).activeTabId).toBe("t3");
    expect(closeTab(s, "gone", id)).toBe(s);
    s = closeTab(s, "t3", id);
    expect(s.activeTabId).toBe("t1");
  });

  it("leaves a fresh draft when the last tab closes, and keeps a lone draft", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = closeTab(s, "t1", id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("t2");
    expect(closeTab(s, "t2", id)).toBe(s);
  });

  it("finds the neighbour: right, else left, else none", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    expect(neighbour(s.tabs, "t1")).toBeUndefined();
    s = openChat(s, "b", id, { newTab: true });
    expect(neighbour(s.tabs, "t1")?.id).toBe("t2");
    expect(neighbour(s.tabs, "t2")?.id).toBe("t1");
  });

  it("moves tabs, including to the first position", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    expect(chats({ ...s, tabs: moveTab(s.tabs, 1, 0) })).toEqual(["b", "a"]);
    expect(chats({ ...s, tabs: moveTab(s.tabs, 0, 5) })).toEqual(["b", "a"]);
    expect(moveTab(s.tabs, 0, 0)).toBe(s.tabs);
    expect(moveTab(s.tabs, 4, 0)).toBe(s.tabs);
  });

  it("jumps and cycles", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    s = openChat(s, "c", id, { newTab: true });
    expect(jumpIndex(s.tabs, 9)).toBe(2);
    expect(jumpIndex(s.tabs, 2)).toBe(1);
    expect(jumpIndex(s.tabs, 1)).toBe(0);
    expect(jumpIndex(s.tabs, 5)).toBe(2);
    expect(cycle(s, 1)).toBe("t1");
    expect(cycle(s, -1)).toBe("t2");
  });

  it("opens drafts: new tab when none, replaces a chat, keeps a draft", () => {
    const id = ids();
    let s = openDraft(initialState(), id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("t1");
    expect(openDraft(s, id)).toBe(s);
    s = openChat(s, "a", id);
    expect(chats(s)).toEqual(["a"]);
    expect(s.activeTabId).toBe("t1");
    s = openDraft(s, id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("t1");
    s = openDraft(s, id, { newTab: true });
    expect(chats(s)).toEqual(["+", "+"]);
    expect(s.activeTabId).toBe("t2");
    s = openLibrary(s, id, { newTab: true });
    s = openDraft(s, id);
    expect(chats(s)).toEqual(["+", "+", "L", "+"]);
    expect(s.activeTabId).toBe("t4");
  });

  it("promotes a draft to its chat in the same tab", () => {
    const id = ids();
    let s = openDraft(initialState(), id);
    s = openDraft(s, id, { newTab: true });
    s = promoteDraft(s, "t1", "a");
    expect(chats(s)).toEqual(["a", "+"]);
    expect(s.activeTabId).toBe("t2");
    expect(promoteDraft(s, "t1", "b")).toBe(s);
    expect(promoteDraft(s, "gone", "b")).toBe(s);
    // The route then focuses the promoted tab instead of opening another.
    s = applyTarget(s, { kind: "chat", id: "a" }, id);
    expect(s.activeTabId).toBe("t1");
    expect(s.tabs).toHaveLength(2);
  });

  it("maps draft routes and history back to drafts", () => {
    expect(targetOf("/new/t1", { draftId: "t1" })).toEqual({
      kind: "draft",
      id: "t1",
    });
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = applyTarget(s, { kind: "draft", id: "t1" }, id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("t1");
    // A closed draft replaces the active chat or draft tab...
    s = openChat(s, "b", id);
    s = applyTarget(s, { kind: "draft", id: "old" }, id);
    expect(chats(s)).toEqual(["+"]);
    expect(s.activeTabId).toBe("old");
    // ...and opens next to any other kind.
    s = openLibrary(s, id, { newTab: true });
    s = applyTarget(s, { kind: "draft", id: "older" }, id);
    expect(chats(s)).toEqual(["+", "L", "+"]);
    expect(s.activeTabId).toBe("older");
    // An open draft is just focused.
    s = applyTarget(s, { kind: "draft", id: "old" }, id);
    expect(s.tabs).toHaveLength(3);
    expect(s.activeTabId).toBe("old");
  });

  it("closes other tabs and tabs to the right", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openDraft(s, id, { newTab: true });
    s = openChat(s, "c", id, { newTab: true });
    expect(chats(s)).toEqual(["a", "+", "c"]);
    const others = closeOthers(s, "t2");
    expect(chats(others)).toEqual(["+"]);
    expect(others.activeTabId).toBe("t2");
    const right = closeToRight(s, "t1");
    expect(chats(right)).toEqual(["a"]);
    expect(right.activeTabId).toBe("t1");
    const kept = closeToRight({ ...s, activeTabId: "t1" }, "t2");
    expect(chats(kept)).toEqual(["a", "+"]);
    expect(kept.activeTabId).toBe("t1");
    const all = closeOthers(s, "t3");
    expect(chats(all)).toEqual(["c"]);
    expect(all.activeTabId).toBe("t3");
    expect(closeToRight(s, "t3")).toBe(s);
    expect(closeOthers(all, "t3")).toBe(all);
    expect(closeOthers(s, "gone")).toBe(s);
  });

  it("saves chats, books and the library; an active draft saves 0", () => {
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
    expect(serialize(initialState())).toEqual({ tabs: [], active: 0 });
  });

  it("restores saved tabs, dropping missing chats and books and duplicates", () => {
    const all = { chat: () => true, book: () => true };
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openBook(s, "x", id, { newTab: true });
    s = openLibrary(s, id, { newTab: true });
    s = { ...s, activeTabId: "t2" };
    const back = restore(serialize(s), all, ids());
    expect(chats(back)).toEqual(["a", "b:x", "L"]);
    expect(back.activeTabId).toBe("t2");
    const saved = {
      tabs: [
        { kind: "chat", id: "a" },
        { kind: "chat", id: "a" },
        { kind: "book", id: "gone" },
        { kind: "library" },
        { kind: "library" },
        { kind: "chat", id: "b" },
      ],
      active: 3,
    };
    const exists = { chat: (c: string) => c === "a", book: () => false };
    // The saved active tab was dropped: no active tab.
    const dropped = restore(saved, exists, ids());
    expect(chats(dropped)).toEqual(["a", "L"]);
    expect(dropped.activeTabId).toBe("");
    const kept = restore({ ...saved, active: 4 }, exists, ids());
    expect(kept.activeTabId).toBe("t2");
    // A saved draft (active 0) restores with no active tab.
    const draft = restore({ ...saved, active: 0 }, exists, ids());
    expect(draft.activeTabId).toBe("");
    expect(restore("junk", all, ids())).toEqual({ tabs: [], activeTabId: "" });
  });

  it("ignores delayed promotion after opening library", () => {
    const id = ids();
    const s = openLibrary(openDraft(initialState(), id), id);
    expect(promoteDraft(s, "t1", "chat")).toBe(s);
  });

  it("maps library and book routes", () => {
    expect(targetOf("/library", {})).toEqual({ kind: "library" });
    expect(targetOf("/books/x", { id: "x" })).toEqual({
      kind: "book",
      id: "x",
    });
  });

  it("opens the library once, replacing the active page", () => {
    const id = ids();
    let s = openLibrary(initialState(), id);
    expect(chats(s)).toEqual(["L"]);
    expect(s.activeTabId).toBe("t1");
    expect(openLibrary(s, id, { newTab: true }).tabs).toBe(s.tabs);
    s = openChat(s, "a", id, { newTab: true });
    s = applyTarget(s, { kind: "library" }, id);
    expect(s.activeTabId).toBe("t1");
    expect(s.tabs).toHaveLength(2);
    s = closeTab(s, "t1", id);
    s = openLibrary(s, id);
    expect(chats(s)).toEqual(["L"]);
    expect(s.activeTabId).toBe("t2");
  });

  it("opens books browser-style", () => {
    const id = ids();
    let s = openLibrary(initialState(), id);
    // From the library, a book takes over its tab.
    s = openBook(s, "x", id);
    expect(chats(s)).toEqual(["b:x"]);
    expect(s.activeTabId).toBe("t1");
    s = openBook(s, "y", id, { newTab: true });
    expect(chats(s)).toEqual(["b:x", "b:y"]);
    s = openBook(s, "x", id);
    expect(s.activeTabId).toBe("t1");
    s = applyTarget(s, { kind: "book", id: "z" }, id);
    expect(chats(s)).toEqual(["b:z", "b:y"]);
    expect(s.activeTabId).toBe("t1");
    const bg = addBook(s, "w", id);
    expect(chats(bg)).toEqual(["b:z", "b:w", "b:y"]);
    expect(bg.activeTabId).toBe(s.activeTabId);
    expect(addBook(bg, "w", id)).toBe(bg);
    expect(addLibrary(bg, id).tabs).toHaveLength(4);
    expect(chats(openBook(initialState(), "x", id))).toEqual(["b:x"]);
    // History back to a draft whose tab now shows a book.
    s = applyTarget(s, { kind: "draft", id: "t1" }, id);
    expect(chats(s)).toEqual(["+", "b:y"]);
    expect(s.activeTabId).toBe("t1");
  });
});
