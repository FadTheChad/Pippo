/** Pure tab-strip rules. `useTabs` owns the state and the route sync. */

export type Tab =
  | { id: string; kind: "dashboard" }
  | { id: string; kind: "chat"; conversationId: string }
  // A chat with no conversation row yet; its route is keyed by the tab id.
  | { id: string; kind: "draft" }
  // At most one.
  | { id: string; kind: "library" }
  | { id: string; kind: "book"; bookId: string };

export type ChatTab = Extract<Tab, { kind: "chat" }>;
export type DraftTab = Extract<Tab, { kind: "draft" }>;
export type BookTab = Extract<Tab, { kind: "book" }>;

export type TabState = { tabs: readonly Tab[]; activeTabId: string };

/** What a route asks to show. */
export type TabTarget =
  | { kind: "dashboard" }
  | { kind: "chat"; id: string }
  | { kind: "draft"; id: string }
  | { kind: "library" }
  | { kind: "book"; id: string };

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

export function isBook(tab: Tab | undefined): tab is BookTab {
  return tab?.kind === "book";
}

export function findBook(tabs: readonly Tab[], bookId: string) {
  return tabs.find((t) => isBook(t) && t.bookId === bookId);
}

export function findLibrary(tabs: readonly Tab[]) {
  return tabs.find((t) => t.kind === "library");
}

export function tabPath(tab: Tab) {
  if (tab.kind === "chat") return `/c/${tab.conversationId}`;
  if (tab.kind === "draft") return `/new/${tab.id}`;
  if (tab.kind === "library") return "/library";
  if (tab.kind === "book") return `/books/${tab.bookId}`;
  return "/";
}

export function targetOf(
  path: string,
  params: Record<string, unknown>,
): TabTarget {
  const { id, draftId } = params;
  if (path.startsWith("/c/") && typeof id === "string") {
    return { kind: "chat", id };
  }
  if (path.startsWith("/new/") && typeof draftId === "string") {
    return { kind: "draft", id: draftId };
  }
  if (path === "/library") return { kind: "library" };
  if (path.startsWith("/books/") && typeof id === "string") {
    return { kind: "book", id };
  }
  return { kind: "dashboard" };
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

/**
 * Browser-style open for library and book tabs: focus `existing`; otherwise
 * replace the active tab unless it is the dashboard or `newTab` is set.
 */
function openPage(
  state: TabState,
  existing: Tab | undefined,
  make: (id: string) => Tab,
  newId: () => string,
  newTab = false,
): TabState {
  if (existing) return { tabs: state.tabs, activeTabId: existing.id };
  const active = activeOf(state);
  if (!newTab && active && active.kind !== "dashboard") {
    return replaceTab(state, active.id, make(active.id));
  }
  const tab = make(newId());
  return { tabs: insertAfterActive(state, tab), activeTabId: tab.id };
}

function addPage(
  state: TabState,
  existing: Tab | undefined,
  make: () => Tab,
): TabState {
  if (existing) return state;
  return {
    tabs: insertAfterActive(state, make()),
    activeTabId: state.activeTabId,
  };
}

export function openLibrary(
  state: TabState,
  newId: () => string,
  opts: { newTab?: boolean } = {},
): TabState {
  const make = (id: string): Tab => ({ id, kind: "library" });
  return openPage(state, findLibrary(state.tabs), make, newId, opts.newTab);
}

export function openBook(
  state: TabState,
  bookId: string,
  newId: () => string,
  opts: { newTab?: boolean } = {},
): TabState {
  const make = (id: string): Tab => ({ id, kind: "book", bookId });
  return openPage(
    state,
    findBook(state.tabs, bookId),
    make,
    newId,
    opts.newTab,
  );
}

/** Adds a background library tab unless one exists. */
export function addLibrary(state: TabState, newId: () => string): TabState {
  return addPage(state, findLibrary(state.tabs), () => ({
    id: newId(),
    kind: "library",
  }));
}

/** Adds a background tab for the book unless one exists. */
export function addBook(
  state: TabState,
  bookId: string,
  newId: () => string,
): TabState {
  return addPage(state, findBook(state.tabs, bookId), () => ({
    id: newId(),
    kind: "book",
    bookId,
  }));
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

/** Applies a route: focus or open what it names, or focus the dashboard. */
export function applyTarget(
  state: TabState,
  target: TabTarget,
  newId: () => string,
): TabState {
  if (target.kind === "chat") return openChat(state, target.id, newId);
  if (target.kind === "library") return openLibrary(state, newId);
  if (target.kind === "book") return openBook(state, target.id, newId);
  if (target.kind === "dashboard") {
    return { tabs: state.tabs, activeTabId: DASHBOARD_ID };
  }
  const tab = state.tabs.find((t) => t.id === target.id);
  if (tab?.kind === "dashboard") return { ...state, activeTabId: tab.id };
  if (isDraft(tab)) return { tabs: state.tabs, activeTabId: tab.id };
  // History back to a tab that was a draft, or to a closed draft.
  if (tab) return replaceTab(state, tab.id, { id: tab.id, kind: "draft" });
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

/** Closes every tab but this one (the dashboard always stays). */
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

export type SavedTab =
  | { kind: "chat"; id: string }
  | { kind: "book"; id: string }
  | { kind: "library" };

/** Saved tabs; `active` is 0 for the dashboard, else the tab's index + 1. */
export type SavedTabs = { tabs: SavedTab[]; active: number };

function saved(tab: Tab): SavedTab | null {
  if (tab.kind === "chat") return { kind: "chat", id: tab.conversationId };
  if (tab.kind === "book") return { kind: "book", id: tab.bookId };
  if (tab.kind === "library") return { kind: "library" };
  return null;
}

/** Drafts are not saved; an active draft saves the dashboard as active. */
export function serialize(state: TabState): SavedTabs {
  const tabs: SavedTab[] = [];
  let active = 0;
  for (const t of state.tabs) {
    const s = saved(t);
    if (!s) continue;
    tabs.push(s);
    if (t.id === state.activeTabId) active = tabs.length;
  }
  return { tabs, active };
}

/** What restore checks against: chats and books that still exist. */
export type Existing = {
  chat: (conversationId: string) => boolean;
  book: (bookId: string) => boolean;
};

/** Reads saved entries, including the older `{ chats: string[] }` shape. */
function savedEntries(value: unknown): { tabs: unknown[]; active: unknown } {
  if (!value || typeof value !== "object") return { tabs: [], active: 0 };
  const v = value as { tabs?: unknown; chats?: unknown; active?: unknown };
  if (Array.isArray(v.tabs)) return { tabs: v.tabs, active: v.active };
  if (Array.isArray(v.chats)) {
    const tabs = v.chats.map((id) => ({ kind: "chat", id }));
    return { tabs, active: v.active };
  }
  return { tabs: [], active: 0 };
}

/**
 * Rebuilds saved tabs, dropping chats and books that no longer exist (and
 * duplicates). A dropped active tab falls back to the dashboard.
 */
export function restore(
  value: unknown,
  exists: Existing,
  newId: () => string,
): TabState {
  const { tabs: entries, active } = savedEntries(value);
  const tabs: Tab[] = [DASHBOARD];
  let activeTabId = DASHBOARD_ID;
  const seen = new Set<string>();
  entries.forEach((entry, i) => {
    if (!entry || typeof entry !== "object") return;
    const { kind, id } = entry as { kind?: unknown; id?: unknown };
    const key = kind === "library" ? "library" : `${kind}:${id}`;
    if (seen.has(key)) return;
    let tab: Tab | null = null;
    if (kind === "library") tab = { id: newId(), kind: "library" };
    else if (typeof id !== "string") return;
    else if (kind === "chat" && exists.chat(id)) {
      tab = { id: newId(), kind: "chat", conversationId: id };
    } else if (kind === "book" && exists.book(id)) {
      tab = { id: newId(), kind: "book", bookId: id };
    }
    if (!tab) return;
    seen.add(key);
    tabs.push(tab);
    if (active === i + 1) activeTabId = tab.id;
  });
  return { tabs, activeTabId };
}
