import { ref } from "vue";
import type {
  ConversationDto_Serialize as Conversation,
  ModelRef,
} from "../bindings";
export const conversations = ref<Conversation[]>([]),
  searchResults = ref<Conversation[] | null>(null);
export function sortList() {
  conversations.value = [...conversations.value].sort(
    (a, b) =>
      Number(b.pinned) - Number(a.pinned) ||
      (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
}
export function patch(id: string, fields: Partial<Conversation>) {
  const change = (c: Conversation) => (c.id === id ? { ...c, ...fields } : c);
  conversations.value = conversations.value.map(change);
  if (searchResults.value)
    searchResults.value = searchResults.value.map(change);
}
export function applyTitle(id: string, title: string) {
  patch(id, { title });
}
export function touch(id: string) {
  patch(id, { updatedAt: Date.now() });
  sortList();
}
export function setModel(id: string, model: ModelRef) {
  patch(id, { model });
}
