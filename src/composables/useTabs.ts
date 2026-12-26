import { computed, effectScope, ref, shallowRef, watch } from "vue";
import * as T from "../lib/tabs";
import { router } from "../router";
import { useChatSessions } from "./useChatSessions";
import { useDrafts } from "./useDrafts";
import { forgetProject, projectId, useProject } from "./useProject";
import { useSettings } from "./useSettings";
import { forgetContext, hasDraftContext } from "./useStudyState";
import { forgetThinking, hasDraftThinking } from "./useThinking";

export type { BookTab, ChatTab, DraftTab, Tab } from "../lib/tabs";

const SAVED_KEY = "pippo:tabs";

const state = shallowRef<T.TabState>(T.initialState());
const tabs = computed(() => state.value.tabs);
const activeTabId = computed(() => state.value.activeTabId);
const activeTab = computed(() => T.activeOf(state.value));
// Bumped to ask the visible chat prompt for focus.
const promptFocus = ref(0);
const pendingClose = shallowRef<{ count: number; next: T.TabState }>();

let count = 0;
// Draft ids live in the URL, which can outlive this counter (a reload).
function newId() {
  let id: string;
  do id = `tab-${++count}`;
  while (state.value.tabs.some((t) => t.id === id));
  return id;
}
// Saving waits for the first restore, so startup never overwrites saved tabs.
let restored = false;
let started = false;

function routeTarget() {
  const route = router.currentRoute.value;
  return T.targetOf(route.path, route.params as Record<string, unknown>);
}

async function navigate(path: string, replace = false) {
  if (router.currentRoute.value.path === path) return;
  await (replace ? router.replace(path) : router.push(path));
}

const draftKey = computed(() =>
  T.isDraft(activeTab.value) ? `new:${activeTab.value.id}` : "",
);
const folder = useProject(() => draftKey.value);
function occupiedDraft(key = draftKey.value) {
  return !!(
    key &&
    (useDrafts().get(key) ||
      hasDraftContext(key) ||
      hasDraftThinking(key) ||
      projectId(key) ||
      (draftKey.value === key && folder.busy.value))
  );
}

function start() {
  if (started) return;
  started = true;
  effectScope(true).run(() => {
    // A first send may promote a draft while confirmation is on screen.
    // Never restore the old tab strip or discard work added after the prompt.
    watch(state, cancelClose, { flush: "sync" });
    // The route decides what is shown; the tab list follows it. Home has
    // no tab of its own: it becomes an empty chat at its own URL.
    watch(
      () => router.currentRoute.value,
      () => {
        const target = routeTarget();
        state.value = T.applyTarget(
          state.value,
          target,
          newId,
          occupiedDraft(),
        );
        if (target.kind === "home" && activeTab.value) {
          void navigate(T.tabPath(activeTab.value), true);
        }
      },
      { immediate: true },
    );

    watch(
      () => tabs.value.filter(T.isDraft).map((tab) => `new:${tab.id}`),
      (next, prev) => {
        for (const key of prev)
          if (!next.includes(key)) {
            useDrafts().forget(key);
            forgetContext(key);
            forgetProject(key);
            forgetThinking(key);
          }
      },
    );

    // Open chat tabs hold their session so replies keep streaming unseen.
    watch(
      () => tabs.value.filter(T.isChat).map((t) => t.conversationId),
      (next, prev = []) => {
        const sessions = useChatSessions();
        for (const id of next) if (!prev.includes(id)) sessions.retain(id);
        for (const id of prev) if (!next.includes(id)) sessions.release(id);
      },
      { immediate: true },
    );

    const { restoreTabs } = useSettings();
    watch([state, restoreTabs], ([s, on]) => {
      if (!on) localStorage.removeItem(SAVED_KEY);
      else if (restored) {
        localStorage.setItem(SAVED_KEY, JSON.stringify(T.serialize(s)));
      }
    });
  });
}

async function openChat(
  conversationId: string,
  opts: { newTab?: boolean; replace?: boolean } = {},
) {
  if (opts.newTab) {
    state.value = T.addChat(state.value, conversationId, newId);
  }
  await navigate(`/c/${conversationId}`, opts.replace);
}

async function openLibrary(opts: { newTab?: boolean; replace?: boolean } = {}) {
  if (opts.newTab) state.value = T.addLibrary(state.value, newId);
  await navigate("/library", opts.replace);
}

async function openBook(
  bookId: string,
  opts: { newTab?: boolean; replace?: boolean } = {},
) {
  if (opts.newTab) state.value = T.addBook(state.value, bookId, newId);
  await navigate(`/books/${bookId}`, opts.replace);
}

/** Opens a chat draft (see `T.openDraft`) and focuses its prompt. */
async function openDraft(opts: { newTab?: boolean } = {}) {
  state.value = T.openDraft(state.value, newId, {
    newTab: opts.newTab || occupiedDraft(),
  });
  if (activeTab.value) await navigate(T.tabPath(activeTab.value));
  promptFocus.value++;
}

/** Turns the draft tab into its new chat, without a history entry. */
async function promoteDraft(tabId: string, conversationId: string) {
  const next = T.promoteDraft(state.value, tabId, conversationId);
  if (next === state.value) return;
  state.value = next;
  if (activeTabId.value === tabId) {
    await navigate(`/c/${conversationId}`, true);
  }
}

async function activate(tabId: string) {
  const tab = tabs.value.find((t) => t.id === tabId);
  if (tab) await navigate(T.tabPath(tab));
}

// Replace, so Back does not land on a closed tab and reopen it.
async function apply(next: T.TabState) {
  const before = activeTabId.value;
  state.value = next;
  if (activeTabId.value !== before && activeTab.value) {
    await navigate(T.tabPath(activeTab.value), true);
  }
}

function requestClose(next: T.TabState, singleId?: string) {
  if (next === state.value) return;
  const kept = singleId ? null : new Set(next.tabs);
  let count = 0;
  for (const tab of tabs.value) {
    if (!T.isDraft(tab) || (kept ? kept.has(tab) : tab.id !== singleId))
      continue;
    if (occupiedDraft(`new:${tab.id}`)) count++;
  }
  if (!count) return apply(next);
  pendingClose.value = { count, next };
}

async function closeTab(tabId: string) {
  await requestClose(T.closeTab(state.value, tabId, newId), tabId);
}

async function closeOthers(tabId: string) {
  await requestClose(T.closeOthers(state.value, tabId));
}

async function closeToRight(tabId: string) {
  await requestClose(T.closeToRight(state.value, tabId));
}

async function confirmCloseDiscard() {
  if (pendingClose.value) await apply(pendingClose.value.next);
}

function cancelClose() {
  pendingClose.value = undefined;
}

async function closeChat(conversationId: string) {
  const tab = T.findChat(tabs.value, conversationId);
  if (tab) await closeTab(tab.id);
}

async function closeBook(bookId: string) {
  const tab = T.findBook(tabs.value, bookId);
  if (tab) await closeTab(tab.id);
}

function move(from: number, to: number) {
  const next = T.moveTab(tabs.value, from, to);
  if (next !== tabs.value) state.value = { ...state.value, tabs: next };
}

async function cycle(step: 1 | -1) {
  await activate(T.cycle(state.value, step));
}

async function jump(n: number) {
  const tab = tabs.value[T.jumpIndex(tabs.value, n)];
  if (tab) await activate(tab.id);
}

/**
 * Restores saved tabs once chats and books have loaded, when the setting is on.
 * A page route opens alongside them; the startup empty chat gives way to the
 * saved active tab, if there is one.
 */
async function restore(
  chatExists: (conversationId: string) => boolean,
  bookExists: (bookId: string) => boolean,
) {
  if (restored) return;
  restored = true;
  // Startup IPC can finish after the user has already started writing or navigating.
  if (
    !useSettings().restoreTabs.value ||
    occupiedDraft() ||
    tabs.value.length > 1
  )
    return;
  let saved: unknown = null;
  try {
    saved = JSON.parse(localStorage.getItem(SAVED_KEY) ?? "null");
  } catch {
    // Corrupt entry: start fresh.
  }
  let next = T.restore(saved, { chat: chatExists, book: bookExists }, newId);
  const target = routeTarget();
  const emptyChat = target.kind === "draft" || target.kind === "home";
  if (!emptyChat || !next.activeTabId) {
    next = T.applyTarget({ ...next, activeTabId: "" }, target, newId);
  }
  state.value = next;
  const active = T.activeOf(next);
  if (active) await navigate(T.tabPath(active), true);
}

export function useTabs() {
  start();
  return {
    tabs,
    activeTabId,
    activeTab,
    promptFocus,
    openChat,
    openLibrary,
    openBook,
    openDraft,
    promoteDraft,
    closeTab,
    closeOthers,
    closeToRight,
    pendingClose,
    confirmCloseDiscard,
    cancelClose,
    closeChat,
    closeBook,
    activate,
    move,
    cycle,
    jump,
    restore,
  };
}
