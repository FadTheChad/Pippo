import { computed, ref, watch } from "vue";
import {
  type ConversationDto_Serialize as ConversationDto,
  commands,
  type ModelRef,
} from "../bindings";
import { notify, notifyError } from "../lib/notify";
import { router } from "../router";
import { errorText } from "../transport";
import { useChatSessions } from "./useChatSessions";
import { useDrafts } from "./useDrafts";
import { useShell } from "./useShell";
import { useTabs } from "./useTabs";

export type { ConversationDto };

const conversations = ref<ConversationDto[]>([]);
const search = ref("");
const searchResults = ref<ConversationDto[] | null>(null);
const searching = ref(false);
const searchError = ref("");
const searchAttempt = ref(0);
const loaded = ref(false);
const loadError = ref(false);

const activeId = computed(() => {
  const route = router.currentRoute.value;
  const id = (route.params as Record<string, unknown>).id;
  return route.path.startsWith("/c/") && typeof id === "string" ? id : null;
});

const activeConversation = computed(
  () => conversations.value.find((c) => c.id === activeId.value) ?? null,
);

function isUnused(c: ConversationDto) {
  return c.title === "New chat" && c.createdAt === c.updatedAt;
}

function sortList() {
  conversations.value = [...conversations.value].sort(
    (a, b) =>
      Number(b.pinned) - Number(a.pinned) ||
      (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
}

const visibleConversations = computed(() =>
  search.value.trim() ? (searchResults.value ?? []) : conversations.value,
);

type OpenOptions = { newTab?: boolean; replace?: boolean };

function go(id: string, opts: OpenOptions = {}) {
  useShell().sidebarOpen.value = false;
  return useTabs().openChat(id, opts);
}

watch([search, searchAttempt], ([q], _, onCleanup) => {
  let active = true;
  const query = q.trim();
  searchResults.value = null;
  searchError.value = "";
  searching.value = !!query;
  if (!query) return;

  const timer = setTimeout(async () => {
    try {
      const result = await commands.searchConversations(query);
      if (result.status === "error") throw result.error;
      if (active) searchResults.value = result.data;
    } catch (error) {
      if (active) searchError.value = errorText(error);
    } finally {
      if (active) searching.value = false;
    }
  }, 200);
  onCleanup(() => {
    active = false;
    clearTimeout(timer);
  });
});

function patch(id: string, p: Partial<ConversationDto>) {
  const apply = (c: ConversationDto) => (c.id === id ? { ...c, ...p } : c);
  conversations.value = conversations.value.map(apply);
  if (searchResults.value) searchResults.value = searchResults.value.map(apply);
}

let creating: Promise<ConversationDto | null> | null = null;

/** Opens an unused chat (reused when one exists), browser-style via tabs. */
async function create(opts: OpenOptions = {}) {
  const active = activeConversation.value;
  const reusable =
    active && isUnused(active) ? active : conversations.value.find(isUnused);
  if (reusable) {
    await go(reusable.id, opts);
    return reusable;
  }
  // Concurrent callers (shortcuts, buttons) share one chat.
  creating ??= insertConversation().finally(() => {
    creating = null;
  });
  const created = await creating;
  if (created) await go(created.id, opts);
  return created;
}

/** Inserts a fresh chat without navigating (the dashboard prompt). */
function createConversation() {
  return insertConversation();
}

async function insertConversation() {
  const r = await commands.createConversation();
  if (r.status === "error") {
    notifyError("Could not create chat", r.error);
    return null;
  }
  conversations.value.unshift(r.data);
  sortList();
  return r.data;
}

async function load() {
  loadError.value = false;
  const r = await commands.listConversations();
  if (r.status === "error") {
    loadError.value = true;
    notifyError("Could not load chats", r.error);
    return;
  }
  conversations.value = r.data;
  loaded.value = true;
  const ids = new Set(r.data.map((c) => c.id));
  await useTabs().restore((id) => ids.has(id));
}

async function select(id: string, opts: OpenOptions = {}) {
  useShell().sidebarOpen.value = false;
  if (opts.newTab || id !== activeId.value) await go(id, opts);
}

async function rename(id: string, title: string) {
  const t = title.trim();
  if (!t) return;
  const r = await commands.renameConversation(id, t);
  if (r.status === "error") notifyError("Could not rename", r.error);
  else patch(id, { title: t });
}

async function togglePin(id: string) {
  const c = conversations.value.find((x) => x.id === id);
  if (!c) return;
  const pinned = !c.pinned;
  const r = await commands.setConversationPinned(id, pinned);
  if (r.status === "error") notifyError("Could not update pin", r.error);
  else {
    patch(id, { pinned });
    sortList();
  }
}

async function remove(id: string) {
  const r = await commands.deleteConversation(id);
  if (r.status === "error") {
    notifyError("Could not delete", r.error);
    return;
  }
  // Close the tab before dropping the chat, so the page's missing-chat
  // handling does not race this navigation.
  await useTabs().closeChat(id);
  useChatSessions().discard(id);
  conversations.value = conversations.value.filter((c) => c.id !== id);
  if (searchResults.value)
    searchResults.value = searchResults.value.filter((c) => c.id !== id);
  useDrafts().set(id, "");
}

async function exportMarkdown(id: string) {
  const r = await commands.exportConversationToFile(id);
  if (r.status === "error") {
    notifyError("Export failed", r.error);
    return;
  }
  if (r.data) {
    notify({ title: "Chat exported", description: r.data, color: "success" });
  }
}

function applyTitle(id: string, title: string) {
  patch(id, { title });
}

function touch(id: string) {
  patch(id, { updatedAt: Date.now() });
  sortList();
}

function setModel(id: string, model: ModelRef) {
  patch(id, { model });
}

export function useConversations() {
  return {
    conversations,
    activeId,
    activeConversation,
    search,
    searching,
    searchError,
    retrySearch: () => searchAttempt.value++,
    visibleConversations,
    loaded,
    loadError,
    load,
    create,
    createConversation,
    select,
    rename,
    togglePin,
    remove,
    exportMarkdown,
    applyTitle,
    touch,
    setModel,
  };
}
