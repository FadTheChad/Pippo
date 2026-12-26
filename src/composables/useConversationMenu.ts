import type { DropdownMenuItem } from "@nuxt/ui";
import { ref } from "vue";
import { findChat } from "../lib/tabs";
import { type ConversationDto, useConversations } from "./useConversations";
import { useTabs } from "./useTabs";

const deleteTarget = ref<ConversationDto | null>(null);
const deleteOpen = ref(false);
// A chat whose page should open its inline rename (asked from a tab).
const renameRequest = ref<string | null>(null);

export function useConversationMenu() {
  const { togglePin, exportMarkdown, remove, select } = useConversations();
  const { tabs } = useTabs();

  function askDelete(c: ConversationDto) {
    deleteTarget.value = c;
    deleteOpen.value = true;
  }

  async function confirmDelete() {
    const c = deleteTarget.value;
    deleteOpen.value = false;
    if (c) await remove(c.id);
  }

  function items(
    c: ConversationDto,
    onRename: () => void,
    messageId?: string | null,
  ) {
    const open = !!findChat(tabs.value, c.id);
    return [
      [
        ...(open
          ? []
          : [
              {
                label: "Open in new tab",
                icon: "i-lucide-square-plus",
                onSelect: () => select(c.id, { newTab: true, messageId }),
              },
            ]),
        {
          label: "Rename",
          icon: "i-lucide-pencil",
          onSelect: onRename,
        },
        {
          label: c.pinned ? "Unpin" : "Pin",
          icon: c.pinned ? "i-lucide-pin-off" : "i-lucide-pin",
          onSelect: () => togglePin(c.id),
        },
        {
          label: "Export as Markdown",
          icon: "i-lucide-download",
          onSelect: () => exportMarkdown(c.id),
        },
      ],
      [
        {
          label: "Delete",
          icon: "i-lucide-trash-2",
          color: "error" as const,
          onSelect: () => askDelete(c),
        },
      ],
    ] satisfies DropdownMenuItem[][];
  }

  return {
    items,
    askDelete,
    confirmDelete,
    deleteTarget,
    deleteOpen,
    renameRequest,
  };
}
