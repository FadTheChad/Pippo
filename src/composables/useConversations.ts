import { computed, ref, shallowRef, watch } from "vue";
import {
  type ConversationDto_Serialize as ConversationDto,
  commands,
  type ConversationSearchHitDto_Serialize as SearchHit,
} from "../bindings";
import { exported } from "../lib/export";
import { notifyError } from "../lib/notify";
import { router } from "../router";
import { errorText } from "../transport";
import {
  conversations,
  patch,
  searchResults,
  sortList,
} from "./conversationState";
import { useChatSessions } from "./useChatSessions";
import { useDrafts } from "./useDrafts";
import { requestMessageJump } from "./useMessageJump";
import { forgetProject } from "./useProject";
import { useShell } from "./useShell";
import { forgetContext } from "./useStudyState";
import { useTabs } from "./useTabs";
import { forgetThinking } from "./useThinking";

export type { ConversationDto };

const search = ref("");
const searching = ref(false);
const searchError = ref("");
const searchAttempt = ref(0);
const searchMatches = shallowRef<Map<string, SearchHit>>();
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

const visibleConversations = computed(() =>
  search.value.trim() ? (searchResults.value ?? []) : conversations.value,
);

watch([() => search.value.trim(), searchAttempt], ([query], _, onCleanup) => {
  let active = true;
  searchResults.value = null;
  searchMatches.value = undefined;
  searchError.value = "";
  searching.value = !!query;
  if (!query) return;

  const timer = setTimeout(async () => {
    try {
      const result = await commands.searchConversations(query);
      if (result.status === "error") throw result.error;
      if (!active) return;
      const matches = new Map<string, SearchHit>();
      searchResults.value = result.data.map((hit) => {
        matches.set(hit.conversation.id, hit);
        return hit.conversation;
      });
      searchMatches.value = matches;
    } catch (error) {
      if (active) searchError.value = errorText(error) || "Try again.";
    } finally {
      if (active) searching.value = false;
    }
  }, 200);
  onCleanup(() => {
    active = false;
    clearTimeout(timer);
  });
});

/**
 * Opens a draft chat; no row exists until its first message.
 * `newTab: false` replaces the current chat tab (see `openDraft` in tabs).
 */
function create(opts: { newTab?: boolean } = {}) {
  useShell().sidebarOpen.value = false;
  return useTabs().openDraft(opts);
}

/** Inserts a fresh chat without navigating (a draft's first message). */
async function createConversation() {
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
  try {
    const r = await commands.listConversations();
    if (r.status === "error") throw r.error;
    conversations.value = r.data;
    loaded.value = true;
    return true;
  } catch (error) {
    loadError.value = true;
    notifyError("Could not load chats", error);
    return false;
  }
}

async function select(
  id: string,
  {
    messageId,
    ...opts
  }: {
    newTab?: boolean;
    replace?: boolean;
    messageId?: string | null;
  } = {},
) {
  if (messageId) requestMessageJump(id, messageId);
  useShell().sidebarOpen.value = false;
  if (opts.newTab || id !== activeId.value) await useTabs().openChat(id, opts);
}

async function rename(id: string, title: string) {
  const t = title.trim();
  if (!t) return;
  const r = await commands.renameConversation(id, t);
  if (r.status === "error") notifyError("Could not rename", r.error);
  else patch(id, { title: r.data });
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
  if (searchResults.value) {
    searchResults.value = searchResults.value.filter((c) => c.id !== id);
    searchMatches.value?.delete(id);
  }
  useDrafts().forget(id);
  forgetContext(id);
  forgetProject(id);
  forgetThinking(id);
}

async function exportMarkdown(id: string) {
  const r = await commands.exportConversationToFile(id);
  if (r.status === "error") {
    notifyError("Export failed", r.error);
    return;
  }
  if (r.data) {
    exported("Chat exported", r.data);
  }
}

export function useConversations() {
  return {
    conversations,
    activeId,
    activeConversation,
    search,
    searching,
    searchError,
    searchMatches,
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
  };
}
