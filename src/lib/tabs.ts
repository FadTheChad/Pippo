/** Pure tab-strip rules. `useTabs` owns the state and the route sync. */

export type Tab =
  | { id: string; kind: "dashboard" }
  | { id: string; kind: "chat"; conversationId: string }
  // A chat with no conversation row yet; its route is keyed by the tab id.
  | { id: string; kind: "draft" };
// future: | { id: string; kind: "notes"; ... }

export type ChatTab = Extract<Tab, { kind: "chat" }>;
export type DraftTab = Extract<Tab, { kind: "draft" }>;

export type TabState = { tabs: readonly Tab[]; activeTabId: string };

/** What a route asks to show. */
export type TabTarget =
  | { kind: "dashboard" }
  | { kind: "chat"; id: string }
  | { kind: "draft"; id: string };

export const DASHBOARD_ID = "dashboard";
export const DASHBOARD: Tab = { id: DASHBOARD_ID, kind: "dashboard" };

export function initialState(): TabState {
  return { tabs: [DASHBOARD], activeTabId: DASHBOARD_ID };
}

export function isChat(tab: Tab | undefined): tab is ChatTab {
  return tab?.kind === "chat";
}

export function isDraft(tab: Tab | undefined): tab is DraftTab {
  return tab?.kind === "draft";
}

export function activeOf(state: TabState) {
  return state.tabs.find((t) => t.id === state.activeTabId);
}

export function findChat(tabs: readonly Tab[], conversationId: string) {
  return tabs.find((t) => isChat(t) && t.conversationId === conversationId);
}

export function tabPath(tab: Tab) {
  if (tab.kind === "chat") return `/c/${tab.conversationId}`;
  if (tab.kind === "draft") return `/new/${tab.id}`;
  return "/";
}

export function targetOf(path: string, params: Record<string, unknown>) {
  const { id, draftId } = params;
  if (path.startsWith("/c/") && typeof id === "string") {
    return { kind: "chat", id } as const;
  }
  if (path.startsWith("/new/") && typeof draftId === "string") {
    return { kind: "draft", id: draftId } as const;
  }
  return { kind: "dashboard" } as const;
}

function insertAfterActive(state: TabState, tab: Tab): readonly Tab[] {
  const at = state.tabs.findIndex((t) => t.id === state.activeTabId);
  const tabs = [...state.tabs];
  tabs.splice(at < 0 ? tabs.length : at + 1, 0, tab);
  return tabs;
}

function replaceTab(state: TabState, tabId: string, tab: Tab): TabState {
  return {
    tabs: state.tabs.map((t) => (t.id === tabId ? tab : t)),
    activeTabId: tab.id,
  };
}

/**
 * Browser-style open: focus an existing tab for the chat; otherwise replace
 * the active chat or draft tab, or open a new tab next to it when the
 * dashboard is active or `newTab` is set.
 */
export function openChat(
  state: TabState,
  conversationId: string,
  newId: () => string,
  opts: { newTab?: boolean } = {},
): TabState {
  const existing = findChat(state.tabs, conversationId);
  if (existing) return { tabs: state.tabs, activeTabId: existing.id };
  const active = activeOf(state);
  if (!opts.newTab && (isChat(active) || isDraft(active))) {
    return replaceTab(state, active.id, {
      id: active.id,
      kind: "chat",
      conversationId,
    });
  }
  const tab: Tab = { id: newId(), kind: "chat", conversationId };
  return { tabs: insertAfterActive(state, tab), activeTabId: tab.id };
}

/** Adds a background tab for the chat (no focus change) unless one exists. */
export function addChat(
  state: TabState,
  conversationId: string,
  newId: () => string,
): TabState {
  if (findChat(state.tabs, conversationId)) return state;
  const tab: Tab = { id: newId(), kind: "chat", conversationId };
  return {
    tabs: insertAfterActive(state, tab),
    activeTabId: state.activeTabId,
  };
}

/** A draft with this id, replacing the active chat or draft tab unless `newTab`. */
function draftAt(state: TabState, id: string, newTab: boolean): TabState {
  const active = activeOf(state);
  if (!newTab && (isChat(active) || isDraft(active))) {
    return replaceTab(state, active.id, { id, kind: "draft" });
  }
  const tab: Tab = { id, kind: "draft" };
  return { tabs: insertAfterActive(state, tab), activeTabId: tab.id };
}

/**
 * Opens a new chat draft. Without `newTab` it replaces the active chat tab
 * (keeping its id), keeps an active draft as is, and opens a new tab from the
 * dashboard. With `newTab` it always opens a new tab.
 */
export function openDraft(
  state: TabState,
  newId: () => string,
  opts: { newTab?: boolean } = {},
): TabState {
  const active = activeOf(state);
  if (!opts.newTab) {
    if (isDraft(active)) return state;
    if (isChat(active)) return draftAt(state, active.id, false);
  }
  return draftAt(state, newId(), true);
}

/** The draft's first message created this chat: the same tab now shows it. */
export function promoteDraft(
  state: TabState,
  tabId: string,
  conversationId: string,
): TabState {
  const tab = state.tabs.find((t) => t.id === tabId);
  if (!isDraft(tab)) return state;
  return {
    tabs: state.tabs.map((t) =>
      t.id === tabId ? { id: tabId, kind: "chat", conversationId } : t,
    ),
    activeTabId: state.activeTabId,
  };
}

/** Applies a route: focus or open the chat or draft, or focus the dashboard. */
export function applyTarget(
  state: TabState,
  target: TabTarget,
  newId: () => string,
): TabState {
  if (target.kind === "chat") return openChat(state, target.id, newId);
  if (target.kind === "dashboard") {
    return { tabs: state.tabs, activeTabId: DASHBOARD_ID };
  }
  const tab = state.tabs.find((t) => t.id === target.id);
  if (tab?.kind === "dashboard") return { ...state, activeTabId: tab.id };
  if (isDraft(tab)) return { tabs: state.tabs, activeTabId: tab.id };
  // History back to a tab that was a draft, or to a closed draft.
  if (isChat(tab))
    return replaceTab(state, tab.id, { id: tab.id, kind: "draft" });
  return draftAt(state, target.id, false);
}

/** Right neighbour, else left; the dashboard as the last resort. */
export function neighbour(tabs: readonly Tab[], tabId: string): Tab {
  const i = tabs.findIndex((t) => t.id === tabId);
  return tabs[i + 1] ?? tabs[i - 1] ?? DASHBOARD;
}

export function closeTab(state: TabState, tabId: string): TabState {
  if (tabId === DASHBOARD_ID || !state.tabs.some((t) => t.id === tabId)) {
    return state;
  }
  const activeTabId =
    state.activeTabId === tabId
      ? neighbour(state.tabs, tabId).id
      : state.activeTabId;
  return { tabs: state.tabs.filter((t) => t.id !== tabId), activeTabId };
}

/** Keeps only `keep(tab, index)` (and the dashboard); focus moves to `tabId` if lost. */
function closeWhere(
  state: TabState,
  tabId: string,
  keep: (tab: Tab, i: number) => boolean,
): TabState {
  if (!state.tabs.some((t) => t.id === tabId)) return state;
  const tabs = state.tabs.filter((t, i) => t.id === DASHBOARD_ID || keep(t, i));
  if (tabs.length === state.tabs.length) return state;
  const activeTabId = tabs.some((t) => t.id === state.activeTabId)
    ? state.activeTabId
    : tabId;
  return { tabs, activeTabId };
}

/** Closes every tab but this one; for the dashboard, every chat tab. */
export function closeOthers(state: TabState, tabId: string): TabState {
  return closeWhere(state, tabId, (t) => t.id === tabId);
}

export function closeToRight(state: TabState, tabId: string): TabState {
  const at = state.tabs.findIndex((t) => t.id === tabId);
  return closeWhere(state, tabId, (_, i) => i <= at);
}

/** Reorders chat tabs; the dashboard stays first. */
export function moveTab(
  tabs: readonly Tab[],
  from: number,
  to: number,
): readonly Tab[] {
  const last = tabs.length - 1;
  const target = Math.min(Math.max(to, 1), last);
  if (from < 1 || from > last || from === target) return tabs;
  const next = [...tabs];
  const [tab] = next.splice(from, 1);
  next.splice(target, 0, tab);
  return next;
}

/** Index for Ctrl+1..9: 9 always means the last tab. */
export function jumpIndex(tabs: readonly Tab[], n: number) {
  return n === 9 ? tabs.length - 1 : Math.min(n - 1, tabs.length - 1);
}

export function cycle(state: TabState, step: 1 | -1): string {
  const { tabs } = state;
  const i = tabs.findIndex((t) => t.id === state.activeTabId);
  return tabs[(i + step + tabs.length) % tabs.length].id;
}

/** Saved chat tabs; `active` is 0 for the dashboard, else the chat's index + 1. */
export type SavedTabs = { chats: string[]; active: number };

/** Drafts are not saved; an active draft saves the dashboard as active. */
export function serialize(state: TabState): SavedTabs {
  const chats = state.tabs.filter(isChat);
  const active = chats.findIndex((t) => t.id === state.activeTabId);
  return { chats: chats.map((t) => t.conversationId), active: active + 1 };
}

/**
 * Rebuilds saved tabs, dropping chats that no longer exist (and duplicates).
 * A dropped active tab falls back to the dashboard.
 */
export function restore(
  saved: unknown,
  exists: (conversationId: string) => boolean,
  newId: () => string,
): TabState {
  const state = initialState();
  if (!saved || typeof saved !== "object") return state;
  const { chats, active } = saved as Partial<SavedTabs>;
  if (!Array.isArray(chats)) return state;
  const tabs: Tab[] = [DASHBOARD];
  let activeTabId = DASHBOARD_ID;
  const seen = new Set<string>();
  chats.forEach((id, i) => {
    if (typeof id !== "string" || seen.has(id) || !exists(id)) return;
    seen.add(id);
    const tab: Tab = { id: newId(), kind: "chat", conversationId: id };
    tabs.push(tab);
    if (active === i + 1) activeTabId = tab.id;
  });
  return { tabs, activeTabId };
}
