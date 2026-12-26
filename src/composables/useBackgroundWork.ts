import { computed } from "vue";
import { noteProgressText } from "../lib/notes";
import { type ChatSession, useChatSessions } from "./useChatSessions";
import { useConversations } from "./useConversations";
import { useLibrary } from "./useLibrary";
import { type NoteJob, useNoteJobs } from "./useNoteJobs";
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

function noteStatus(note: NoteJob) {
  if (note.stopping) return "Stopping…";
  const phase = note.phase === "thinking" ? "Thinking" : "Writing notes";
  return note.progress
    ? `${phase} · ${noteProgressText(note.progress)}`
    : phase;
}

function chatStatus(session: ChatSession | undefined, review: boolean) {
  if (session?.stopping.value) return "Stopping…";
  if (
    session?.reconciling.value ||
    (session?.locked.value && !session.busy.value)
  )
    return "Finishing…";
  if (review) return "Review needed";
  if (!session?.busy.value) return;
  return session.status.value === "submitted" ? "Connecting…" : "Responding";
}

export function useBackgroundWork() {
  const { activeTab, openLibrary } = useTabs();
  const { conversations, select } = useConversations();
  const { peek } = useChatSessions();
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

  const chat = computed(() => (chatId.value ? peek(chatId.value) : undefined));
  const current = computed(() => {
    if (activeNote.value) return noteStatus(activeNote.value);
    const session = chat.value;
    const status = chatStatus(
      session,
      !!chatId.value && hasPendingReview(chatId.value),
    );
    if (status !== "Responding" || !session) return status;
    // Inspect live parts only for the foreground chat, not on every background token.
    const last = session.messages.value.at(-1);
    const part = last?.role === "assistant" ? last.parts.at(-1) : undefined;
    if (part?.type === "reasoning" && part.state === "streaming")
      return "Thinking…";
    if (part?.type === "text" && part.state === "streaming") return "Writing…";
    return status;
  });

  // Sessions outlive tabs. A review can pause a reply, but is still one task.
  const chats = computed(() => {
    const tasks: Task[] = [];
    for (const chat of conversations.value) {
      if (chat.id === chatId.value) continue;
      const status = chatStatus(peek(chat.id), hasPendingReview(chat.id));
      if (!status) continue;
      const review = status === "Review needed";
      tasks.push({
        id: `chat:${chat.id}`,
        label: chat.title || "Untitled",
        status,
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
        status: noteStatus(note),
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
  return { chatId, chat, activeNote, current, background };
}
