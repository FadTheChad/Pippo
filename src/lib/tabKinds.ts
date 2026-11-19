import { type ComputedRef, computed } from "vue";
import { useConversations } from "../composables/useConversations";
import { useTabs } from "../composables/useTabs";

/** Something a new tab can hold. The tab bar's "+" opens the first kind. */
export type NewTabKind = {
  kind: "chat" | "notes";
  label: string;
  icon: string;
  kbds: string[];
  /** Opens a new one in a new tab; `newTab: false` replaces the current tab. */
  open: (opts?: { newTab?: boolean }) => Promise<void>;
};

export function useNewTabKinds(): ComputedRef<NewTabKind[]> {
  const { create } = useConversations();
  const { openLibrary } = useTabs();
  return computed(() => [
    {
      kind: "chat",
      label: "New chat",
      icon: "i-lucide-square-pen",
      kbds: ["meta", "T"],
      open: ({ newTab = true } = {}) => create({ newTab }),
    },
    {
      kind: "notes",
      label: "Notes",
      icon: "i-lucide-book-open",
      kbds: ["meta", "shift", "N"],
      open: ({ newTab = true } = {}) => openLibrary({ newTab }),
    },
  ]);
}
