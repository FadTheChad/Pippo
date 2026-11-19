import { computed, effectScope, shallowRef, watch } from "vue";
import * as T from "../lib/tabs";
import { router } from "../router";
import { useChatSessions } from "./useChatSessions";
import { useSettings } from "./useSettings";

export type { ChatTab, Tab } from "../lib/tabs";

const SAVED_KEY = "pippo:tabs";

const state = shallowRef<T.TabState>(T.initialState());
const tabs = computed(() => state.value.tabs);
const activeTabId = computed(() => state.value.activeTabId);
const activeTab = computed(() =>
  tabs.value.find((t) => t.id === activeTabId.value),
);

let count = 0;
const newId = () => `tab-${++count}`;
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

function start() {
  if (started) return;
  started = true;
  effectScope(true).run(() => {
    // The route decides what is shown; the tab list follows it.
    watch(
      () => router.currentRoute.value,
      () => {
        state.value = T.applyTarget(state.value, routeTarget(), newId);
      },
      { immediate: true },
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

async function openDashboard() {
  await navigate("/");
}

async function activate(tabId: string) {
  const tab = tabs.value.find((t) => t.id === tabId);
  if (tab) await navigate(T.tabPath(tab));
}

async function closeTab(tabId: string) {
  const wasActive = activeTabId.value === tabId;
  state.value = T.closeTab(state.value, tabId);
  // Replace, so Back does not land on the closed chat and reopen it.
  if (wasActive && activeTab.value) {
    await navigate(T.tabPath(activeTab.value), true);
  }
}

async function closeChat(conversationId: string) {
  const tab = T.findChat(tabs.value, conversationId);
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
 * Restores saved tabs once chats have loaded, when the setting is on.
 * The tab for the current route is kept.
 */
async function restore(exists: (conversationId: string) => boolean) {
  if (restored) return;
  restored = true;
  if (!useSettings().restoreTabs.value) return;
  let saved: unknown = null;
  try {
    saved = JSON.parse(localStorage.getItem(SAVED_KEY) ?? "null");
  } catch {
    // Corrupt entry: start fresh.
  }
  let next = T.restore(saved, exists, newId);
  const target = routeTarget();
  if (target.kind === "chat") {
    next = T.applyTarget(T.addChat(next, target.id, newId), target, newId);
  }
  state.value = next;
  const active = activeTab.value;
  if (active) await navigate(T.tabPath(active), true);
}

export function useTabs() {
  start();
  return {
    tabs,
    activeTabId,
    activeTab,
    openChat,
    openDashboard,
    closeTab,
    closeChat,
    activate,
    move,
    cycle,
    jump,
    restore,
  };
}
