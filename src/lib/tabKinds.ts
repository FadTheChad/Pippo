import { type ComputedRef, computed } from "vue";
import { useConversations } from "../composables/useConversations";

/** Something a new tab can hold. The tab bar's "+" opens the first kind. */
export type NewTabKind = {
  kind: "chat";
  label: string;
  icon: string;
  kbds: string[];
  /** Opens a new one in a new tab; `newTab: false` replaces the current tab. */
  open: (opts?: { newTab?: boolean }) => Promise<void>;
};

export function useNewTabKinds(): ComputedRef<NewTabKind[]> {
  const { create } = useConversations();
  return computed(() => [
    {
      kind: "chat",
      label: "New chat",
      icon: "i-lucide-square-pen",
      kbds: ["meta", "T"],
      open: ({ newTab = true } = {}) => create({ newTab }),
    },
  ]);
}
