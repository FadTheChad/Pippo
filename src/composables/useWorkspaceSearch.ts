import { ref, shallowRef, watch } from "vue";
import {
  commands,
  type NoteSummary,
  type ConversationSearchHitDto_Serialize as SearchHit,
} from "../bindings";
import { errorText } from "../transport";
export function useWorkspaceSearch() {
  const term = ref(""),
    notes = shallowRef<NoteSummary[]>([]),
    chats = shallowRef<SearchHit[]>([]),
    error = ref(""),
    loading = ref(false),
    attempt = ref(0);
  watch([() => term.value.trim(), attempt], ([query], _, cleanup) => {
    notes.value = [];
    chats.value = [];
    error.value = "";
    loading.value = !!query;
    if (!query) return;
    let current = true;
    const timer = setTimeout(async () => {
      try {
        const [c, n] = await Promise.all([
          commands.searchConversations(query),
          commands.searchNotes(query),
        ]);
        if (!current) return;
        if (c.status === "ok") chats.value = c.data;
        if (n.status === "ok") notes.value = n.data;
        if (c.status === "error") throw c.error;
        if (n.status === "error") throw n.error;
      } catch (e) {
        if (current)
          error.value = errorText(e) || "Could not search the workspace.";
      } finally {
        if (current) loading.value = false;
      }
    }, 150);
    cleanup(() => {
      current = false;
      clearTimeout(timer);
    });
  });
  return {
    term,
    notes,
    chats,
    error,
    loading,
    retry: () => attempt.value++,
  };
}
