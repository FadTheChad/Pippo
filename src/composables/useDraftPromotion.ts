import { computed, shallowReactive } from "vue";
import { useChatSessions } from "./useChatSessions";
import { useConversations } from "./useConversations";
import { useDrafts } from "./useDrafts";
import { promoteProject } from "./useProject";
import { promoteContext } from "./useStudyState";
import { useTabs } from "./useTabs";
import { promoteThinking } from "./useThinking";

// A draft can be remounted while its first send is waiting on native storage.
const promoting = shallowReactive(new Set<string>());
export function useDraftPromotion(draft: () => string | undefined) {
  const { createConversation, remove } = useConversations();
  const { promoteDraft, tabs } = useTabs();
  const sessions = useChatSessions();
  const drafts = useDrafts();
  const starting = computed(() => {
    const tabId = draft();
    return !!tabId && promoting.has(tabId);
  });
  async function start(
    text: string,
    accepted: (id: string, remaining: string) => void,
  ) {
    const tabId = draft();
    if (!tabId || !text || starting.value) return;
    const key = `new:${tabId}`;
    const present = () =>
      tabs.value.some((t) => t.id === tabId && t.kind === "draft");
    promoting.add(tabId);
    try {
      const created = await createConversation();
      if (!created) return;
      const { id } = created;
      if (!present() || !(await promoteProject(key, id))) {
        await remove(id);
        return;
      }
      sessions.retain(id);
      try {
        promoteContext(key, id);
        promoteThinking(key, id);
        if (!present() || !(await sessions.send(id, text))) {
          if (present()) {
            await promoteProject(id, key);
            promoteThinking(id, key);
            promoteContext(id, key);
          }
          await remove(id);
          return;
        }
        const latest = drafts.get(key);
        const remaining = latest.trim() === text ? "" : latest;
        drafts.forget(key);
        if (remaining) drafts.set(id, remaining);
        accepted(id, remaining);
        await promoteDraft(tabId, id);
      } finally {
        sessions.release(id);
      }
    } finally {
      promoting.delete(tabId);
    }
  }
  return { starting, start };
}
