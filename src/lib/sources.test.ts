import { expect, it } from "vitest";
import { citations } from "./sources";

it("allows navigation only to well-formed library results", () => {
  const row = {
    bookId: "b",
    sectionId: "s",
    title: "Mechanics",
    startPage: 2,
    endPage: 5,
  };
  const tool = {
    type: "dynamic-tool" as const,
    state: "output-available" as const,
    toolName: "search_books",
    toolCallId: "r",
    input: {},
    output: JSON.stringify([row, { ...row, startPage: 0 }]),
  };
  expect(citations(tool)).toEqual([row]);
  expect(citations({ ...tool, toolName: "different" })).toEqual([]);
  const note = { bookId: "b", noteId: "n", title: "Field notes" };
  expect(
    citations({
      ...tool,
      toolName: "selected_source",
      output: JSON.stringify(note),
    }),
  ).toEqual([note]);
});
