import { ref, watch } from "vue";
import {
  type ConversationDto_Serialize,
  commands,
  type NoteSummary,
} from "../bindings";
import { errorText } from "../transport";
export function useWorkspaceSearch() {
  const term = ref(""),
    notes = ref<NoteSummary[]>([]),
    chats = ref<ConversationDto_Serialize[]>([]),
    error = ref(""),
    loading = ref(false),
    attempt = ref(0);
  watch([term, attempt], ([text], _, cleanup) => {
    notes.value = [];
    chats.value = [];
    error.value = "";
    loading.value = !!text.trim();
    if (!text.trim()) return;
    let current = true;
    const timer = setTimeout(async () => {
      try {
        const [c, n] = await Promise.all([
          commands.searchConversations(text),
          commands.searchNotes(text),
        ]);
        if (!current) return;
        if (c.status === "error") throw c.error;
        if (n.status === "error") throw n.error;
        chats.value = c.data;
        notes.value = n.data;
      } catch (e) {
        if (current) error.value = errorText(e);
      } finally {
        if (current) loading.value = false;
      }
    }, 150);
    cleanup(() => {
      current = false;
      clearTimeout(timer);
    });
  });
  return { term, notes, chats, error, loading, retry: () => attempt.value++ };
}
