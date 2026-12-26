import type { CommandPaletteGroup, CommandPaletteItem } from "@nuxt/ui";
import { computed } from "vue";
import { type ConversationDto, useConversations } from "./useConversations";
import { useLibrary } from "./useLibrary";
import { useSettings } from "./useSettings";
import { useShell } from "./useShell";
import { useStudyNavigation } from "./useStudyNavigation";
import { useTabs } from "./useTabs";
import { useWorkspaceSearch } from "./useWorkspaceSearch";

export function useCommandPalette() {
  const { paletteOpen, toggleSidebar } = useShell();
  const { conversations, select, create } = useConversations();
  const { books, pickAndImport } = useLibrary();
  const { activeTabId, closeTab, openLibrary } = useTabs();
  const { openSource } = useStudyNavigation();
  const { openSettings } = useSettings();
  const { term, chats, notes, error, loading, retry } = useWorkspaceSearch();

  function chatItem(
    chat: ConversationDto,
    messageId?: string | null,
    excerpt?: string | null,
  ) {
    return {
      label: chat.title || "Untitled",
      description: excerpt ?? undefined,
      icon: chat.pinned ? "i-lucide-pin" : "i-lucide-message-square",
      onSelect: () => select(chat.id, { messageId }),
    };
  }

  const actions: CommandPaletteItem[] = [
    {
      label: "New chat",
      icon: "i-lucide-square-pen",
      kbds: ["meta", "n"],
      onSelect: () => create(),
    },
    {
      label: "New tab",
      icon: "i-lucide-square-plus",
      kbds: ["meta", "t"],
      onSelect: () => create({ newTab: true }),
    },
    {
      label: "Open library",
      icon: "i-lucide-book-open",
      kbds: ["meta", "shift", "n"],
      onSelect: () => openLibrary(),
    },
    {
      label: "Import PDF",
      icon: "i-lucide-upload",
      onSelect: async () => {
        await openLibrary();
        await pickAndImport();
      },
    },
    {
      label: "Close tab",
      icon: "i-lucide-x",
      kbds: ["meta", "w"],
      onSelect: () => closeTab(activeTabId.value),
    },
    {
      label: "Settings",
      icon: "i-lucide-settings",
      kbds: ["meta", ","],
      onSelect: openSettings,
    },
    {
      label: "Toggle sidebar",
      icon: "i-lucide-panel-left",
      kbds: ["meta", "b"],
      onSelect: toggleSidebar,
    },
  ];
  const bookItems = computed(() =>
    books.value.map((book) => ({
      label: book.title,
      description: book.author ?? undefined,
      icon: "i-lucide-book-open",
      onSelect: () => openSource(book.id, null, null),
    })),
  );
  const bookTitles = computed(
    () => new Map(books.value.map((book) => [book.id, book.title])),
  );
  const groups = computed<CommandPaletteGroup[]>(() => {
    if (!paletteOpen.value) return [];
    const searching = !!term.value.trim();
    const result: CommandPaletteGroup[] = [
      {
        id: "chats",
        label: "Chats",
        ignoreFilter: searching,
        items: searching
          ? chats.value.map((hit) =>
              chatItem(hit.conversation, hit.messageId, hit.excerpt),
            )
          : conversations.value.map((chat) => chatItem(chat)),
      },
      { id: "books", label: "Books", items: bookItems.value },
      {
        id: "notes",
        label: "Notes",
        ignoreFilter: true,
        items: notes.value.map((note) => ({
          label: note.title,
          suffix: bookTitles.value.get(note.bookId),
          icon: "i-lucide-notebook",
          onSelect: () => openSource(note.bookId, null, null, note.id),
        })),
      },
    ];
    if (error.value)
      result.push({
        id: "failed",
        ignoreFilter: true,
        items: [
          {
            label: "Retry search",
            description: error.value,
            ui: {
              itemDescription:
                "line-clamp-none whitespace-normal wrap-anywhere",
            },
            onSelect: (event) => {
              event.preventDefault();
              retry();
            },
          },
        ],
      });
    result.push({ id: "actions", label: "Actions", items: actions });
    return result;
  });
  return { paletteOpen, term, loading, groups };
}
