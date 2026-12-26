// @vitest-environment happy-dom
import { expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useLibrary } from "./useLibrary";

vi.mock("../router", () => ({ router: {} }));
vi.mock("../bindings", () => ({ commands: { importBook: vi.fn() } }));
vi.mock("../lib/notify", () => ({ notify: vi.fn(), notifyError: vi.fn() }));

it("keeps individual failures off the activity list and retries only the chosen PDF once", async () => {
  const library = useLibrary();
  const book = {
    id: "A",
    title: "First",
    fileName: "first.pdf",
    author: null,
    pageCount: 1,
    sectionCount: 1,
    noteCount: 0,
    createdAt: 1,
    updatedAt: 1,
  };
  const importer = vi.mocked(commands.importBook);
  importer
    .mockResolvedValueOnce({ status: "ok", data: book })
    .mockRejectedValueOnce(new Error("File unreadable"))
    .mockRejectedValueOnce(new Error("File missing"));
  await library.import(["first.pdf", "folder/next.pdf", "removed.pdf"]);
  expect(library.importing.value).toEqual([]);
  const [retry, dismiss] = library.importRows.value;
  expect(retry).toMatchObject({
    fileName: "next.pdf",
    error: "File unreadable",
    status: "Failed",
  });
  expect(dismiss.error).toBe("File missing");
  library.removeImport(dismiss.id);
  importer.mockResolvedValueOnce({
    status: "ok",
    data: { ...book, id: "B", fileName: "next.pdf" },
  });
  const pending = library.retryImport(retry.id);
  library.retryImport(retry.id);
  await pending;
  expect(importer).toHaveBeenCalledTimes(4);
  expect(importer).toHaveBeenLastCalledWith("folder/next.pdf");
  expect(library.importRows.value).toEqual([]);
  expect(library.books.value.map((b) => b.id)).toEqual(["A", "B"]);
});
