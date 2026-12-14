import type { StudySource } from "../bindings";
import { readerState, setContext } from "./useStudyState";
import { useTabs } from "./useTabs";

export function useStudyNavigation() {
  const tabs = useTabs();
  async function ask(bookId: string, label: string, source: StudySource) {
    await tabs.openDraft({ newTab: true });
    const tab = tabs.activeTab.value;
    if (tab?.kind === "draft")
      setContext(`new:${tab.id}`, {
        library: { mode: "selected", books: [bookId] },
        attachment: { bookId, label, source },
      });
  }
  async function openSource(
    bookId: string,
    sectionId: string | null,
    page: number | null,
    noteId: string | null = null,
  ) {
    const view = readerState(bookId);
    view.noteId = noteId;
    if (sectionId) view.sectionId = sectionId;
    view.page = page;
    view.navigation++;
    await tabs.openBook(bookId, { newTab: true });
  }
  return { ask, openSource };
}
