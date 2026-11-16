import type { DropdownMenuItem } from "@nuxt/ui";
import { ref } from "vue";
import { type ConversationDto, useConversations } from "./useConversations";

const deleteTarget = ref<ConversationDto | null>(null);
const deleteOpen = ref(false);

export function useConversationMenu() {
  const { togglePin, exportMarkdown, remove } = useConversations();

  function askDelete(c: ConversationDto) {
    deleteTarget.value = c;
    deleteOpen.value = true;
  }

  async function confirmDelete() {
    const c = deleteTarget.value;
    deleteOpen.value = false;
    if (c) await remove(c.id);
  }

  function items(c: ConversationDto, onRename: () => void) {
    return [
      [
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

  return { items, askDelete, confirmDelete, deleteTarget, deleteOpen };
}
