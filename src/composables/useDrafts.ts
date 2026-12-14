const drafts = new Map<string, string>();
const positions = new Map<string, number>();

export function useDrafts() {
  return {
    position: (id: string) => positions.get(id),
    savePosition: (id: string, position: number | undefined) => {
      if (position === undefined) positions.delete(id);
      else positions.set(id, position);
    },
    get: (conversationId: string) => drafts.get(conversationId) ?? "",
    set: (conversationId: string, text: string) => {
      if (text) drafts.set(conversationId, text);
      else drafts.delete(conversationId);
    },
  };
}
