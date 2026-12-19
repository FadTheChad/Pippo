import { computed } from "vue";
import { useChatSessions } from "./useChatSessions";
import { useConversations } from "./useConversations";
import { useLibrary } from "./useLibrary";
import { useNoteJobs } from "./useNoteJobs";
import { hasPendingReview } from "./useProject";
import { useStudyNavigation } from "./useStudyNavigation";
import { readerState } from "./useStudyState";
import { useTabs } from "./useTabs";

type Task = {
  id: string;
  label: string;
  status: string;
  icon: string;
  review?: boolean;
  open: () => Promise<void>;
};

export function useBackgroundWork() {
  const { activeTab, openLibrary } = useTabs();
  const { conversations, select } = useConversations();
  const { isStreaming } = useChatSessions();
  const { active: notes } = useNoteJobs();
  const { importing } = useLibrary();
  const { openSource } = useStudyNavigation();

  const chatId = computed(() =>
    activeTab.value?.kind === "chat" ? activeTab.value.conversationId : null,
  );
  const activeNote = computed(() => {
    const tab = activeTab.value;
    if (tab?.kind !== "book" || !notes.value.length) return;
    const { noteId } = readerState(tab.bookId);
    return notes.value.find((job) => job.id === noteId);
  });

  // Sessions outlive tabs. A review can pause a reply, but is still one task.
  const chats = computed(() => {
    const tasks: Task[] = [];
    for (const chat of conversations.value) {
      if (chat.id === chatId.value) continue;
      const review = hasPendingReview(chat.id);
      if (!review && !isStreaming(chat.id)) continue;
      tasks.push({
        id: `chat:${chat.id}`,
        label: chat.title || "Untitled",
        status: review ? "Awaiting review" : "Responding",
        icon: review ? "i-lucide-file-clock" : "i-lucide-message-square",
        review,
        open: () => select(chat.id, { newTab: true }),
      });
    }
    return tasks.sort((a, b) => Number(!!b.review) - Number(!!a.review));
  });
  const background = computed(() => {
    if (!notes.value.length && !importing.value.length) return chats.value;
    const tasks = [...chats.value];
    for (const note of notes.value) {
      if (note.id === activeNote.value?.id) continue;
      tasks.push({
        id: `note:${note.id}`,
        label: note.title,
        status: note.stopping
          ? "Stopping"
          : note.phase === "thinking"
            ? "Thinking"
            : "Making notes",
        icon: "i-lucide-notebook",
        open: () => openSource(note.bookId, null, null, note.id),
      });
    }
    for (const book of importing.value) {
      tasks.push({
        id: `import:${book.id}`,
        label: book.fileName,
        status: book.status,
        icon: "i-lucide-upload",
        open: () => openLibrary({ newTab: true }),
      });
    }
    return tasks;
  });
  return { chatId, activeNote, background };
}
