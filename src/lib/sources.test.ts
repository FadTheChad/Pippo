import { expect, it } from "vitest";
import { citationKey, citations } from "./sources";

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

it("keeps whole search destinations and distinguishes excerpt coverage at the same pages", () => {
  const row = {
    bookId: "b",
    sectionId: "s",
    title: "Chapter",
    startPage: 3,
    endPage: 5,
  };
  const tool = {
    type: "dynamic-tool" as const,
    state: "output-available" as const,
    toolName: "search_books",
    toolCallId: "r",
    input: {},
    output: JSON.stringify({
      matches: [row, { ...row, endPage: 2 }],
      truncated: true,
    }),
  };
  expect(citations(tool)).toEqual([row]);
  const excerpt = {
    ...row,
    truncated: true,
    includedChars: 90,
    totalChars: 600,
  };
  const selected = { ...tool, toolName: "selected_source", output: excerpt };
  expect(citations(selected)).toEqual([excerpt]);
  expect(citationKey(excerpt)).not.toBe(citationKey(row));
  expect(
    citations({ ...selected, output: { ...excerpt, totalChars: 80 } }),
  ).toEqual([]);
  expect(
    citations({ ...selected, output: { ...excerpt, truncated: false } }),
  ).toEqual([]);
  expect(citations({ ...tool, output: { matches: row } })).toEqual([]);
});
