const drafts = new Map<string, string>();

export function useDrafts() {
  return {
    get: (conversationId: string) => drafts.get(conversationId) ?? "",
    set: (conversationId: string, text: string) => {
      if (text) drafts.set(conversationId, text);
      else drafts.delete(conversationId);
    },
  };
}
