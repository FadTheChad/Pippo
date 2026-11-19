/** Pure tab-strip rules. `useTabs` owns the state and the route sync. */

export type Tab =
  | { id: string; kind: "dashboard" }
  | { id: string; kind: "chat"; conversationId: string };
// future: | { id: string; kind: "notes"; ... }

export type ChatTab = Extract<Tab, { kind: "chat" }>;

export type TabState = { tabs: readonly Tab[]; activeTabId: string };

/** What a route asks to show. */
export type TabTarget = { kind: "dashboard" } | { kind: "chat"; id: string };

export const DASHBOARD_ID = "dashboard";
export const DASHBOARD: Tab = { id: DASHBOARD_ID, kind: "dashboard" };

export function initialState(): TabState {
  return { tabs: [DASHBOARD], activeTabId: DASHBOARD_ID };
}

export function isChat(tab: Tab | undefined): tab is ChatTab {
  return tab?.kind === "chat";
}

export function findChat(tabs: readonly Tab[], conversationId: string) {
  return tabs.find((t) => isChat(t) && t.conversationId === conversationId);
}

export function tabPath(tab: Tab) {
  return tab.kind === "chat" ? `/c/${tab.conversationId}` : "/";
}

export function targetOf(path: string, params: Record<string, unknown>) {
  const id = params.id;
  return path.startsWith("/c/") && typeof id === "string"
    ? ({ kind: "chat", id } as const)
    : ({ kind: "dashboard" } as const);
}

function insertAfterActive(state: TabState, tab: Tab): readonly Tab[] {
  const at = state.tabs.findIndex((t) => t.id === state.activeTabId);
  const tabs = [...state.tabs];
  tabs.splice(at < 0 ? tabs.length : at + 1, 0, tab);
  return tabs;
}

/**
 * Browser-style open: focus an existing tab for the chat; otherwise replace
 * the active chat tab, or open a new tab next to it when the dashboard is
 * active or `newTab` is set.
 */
export function openChat(
  state: TabState,
  conversationId: string,
  newId: () => string,
  opts: { newTab?: boolean } = {},
): TabState {
  const existing = findChat(state.tabs, conversationId);
  if (existing) return { tabs: state.tabs, activeTabId: existing.id };
  const active = state.tabs.find((t) => t.id === state.activeTabId);
  if (!opts.newTab && isChat(active)) {
    return {
      tabs: state.tabs.map((t) =>
        t.id === active.id ? { ...active, conversationId } : t,
      ),
      activeTabId: active.id,
    };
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

/** Applies a route: focus or open the chat, or focus the dashboard. */
export function applyTarget(
  state: TabState,
  target: TabTarget,
  newId: () => string,
): TabState {
  if (target.kind === "dashboard") {
    return { tabs: state.tabs, activeTabId: DASHBOARD_ID };
  }
  return openChat(state, target.id, newId);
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

export type SavedTabs = { chats: string[]; active: number };

export function serialize(state: TabState): SavedTabs {
  const chats = state.tabs.filter(isChat).map((t) => t.conversationId);
  const active = state.tabs.findIndex((t) => t.id === state.activeTabId);
  return { chats, active: Math.max(active, 0) };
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
