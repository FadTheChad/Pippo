import { describe, expect, it } from "vitest";
import {
  addChat,
  applyTarget,
  closeTab,
  cycle,
  DASHBOARD_ID,
  initialState,
  jumpIndex,
  moveTab,
  openChat,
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
  s.tabs.map((t) => (t.kind === "chat" ? t.conversationId : "*"));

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

  it("restores saved tabs, dropping missing chats and duplicates", () => {
    const id = ids();
    let s = openChat(initialState(), "a", id);
    s = openChat(s, "b", id, { newTab: true });
    const saved = serialize(s);
    expect(saved).toEqual({ chats: ["a", "b"], active: 2 });
    const back = restore(saved, () => true, ids());
    expect(chats(back)).toEqual(["*", "a", "b"]);
    expect(back.activeTabId).toBe("t2");
    const dropped = restore(
      { chats: ["a", "a", "b"], active: 3 },
      (c) => c === "a",
      ids(),
    );
    expect(chats(dropped)).toEqual(["*", "a"]);
    expect(dropped.activeTabId).toBe(DASHBOARD_ID);
    expect(chats(restore("junk", () => true, ids()))).toEqual(["*"]);
  });
});
