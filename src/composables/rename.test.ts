// @vitest-environment happy-dom
import { expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useConversations } from "./useConversations";
import { useLibrary } from "./useLibrary";

vi.mock("../router", () => ({ router: {} }));
vi.mock("../bindings", () => ({
  commands: { renameBook: vi.fn(), renameConversation: vi.fn() },
}));
it("uses the stored title immediately for chats, book rows and rename targets", async () => {
  const { rename, conversations } = useConversations();
  const library = useLibrary();
  const item = { id: "1", title: "old", updatedAt: 1, createdAt: 1 };
  const book = {
    ...item,
    fileName: "old.pdf",
    author: null,
    sectionCount: 1,
    noteCount: 0,
    pageCount: 1,
  };
  conversations.value = [{ ...item, model: null, pinned: false }];
  library.books.value = [book];
  library.askRename({ ...book });
  const title = "A   tide";
  vi.mocked(commands.renameConversation).mockResolvedValueOnce({
    status: "ok",
    data: "A tide",
  });
  vi.mocked(commands.renameBook).mockResolvedValueOnce({
    status: "ok",
    data: "A tide",
  });
  await rename("1", title);
  await library.rename("1", title);
  expect(conversations.value[0].title).toBe("A tide");
  expect(library.books.value[0].title).toBe("A tide");
  expect(library.renameTarget.value?.title).toBe("A tide");
});
