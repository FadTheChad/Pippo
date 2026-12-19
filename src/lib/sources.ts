import { getToolName } from "ai";
import type { ToolPart } from "./tools";
export type Citation = {
  bookId: string;
  title: string;
  truncated?: boolean;
  includedChars?: number;
  totalChars?: number;
} & (
  | { noteId: string; sectionId?: never; startPage?: never; endPage?: never }
  | { noteId?: never; sectionId: string; startPage: number; endPage: number }
);
export const citationKey = (c: Citation) =>
  `${c.bookId}:${c.noteId ?? c.sectionId}:${c.startPage ?? ""}:${c.endPage ?? ""}:${c.truncated ? "excerpt" : ""}`;
/** Only native tool results supply navigable destinations, never Markdown. */
export function citations(part: ToolPart): Citation[] {
  if (
    part.state !== "output-available" ||
    !["read_section", "search_books", "selected_source"].includes(
      getToolName(part),
    )
  )
    return [];
  try {
    const output =
      typeof part.output === "string" ? JSON.parse(part.output) : part.output;
    // A truncated search omits other matches, not part of an individual citation.
    const rows =
      getToolName(part) === "search_books"
        ? (output?.matches ?? output)
        : [output];
    if (!Array.isArray(rows)) return [];
    return rows.filter(
      (v): v is Citation =>
        v &&
        typeof v.bookId === "string" &&
        typeof v.title === "string" &&
        (v.truncated === undefined || typeof v.truncated === "boolean") &&
        ((v.includedChars === undefined && v.totalChars === undefined) ||
          (Number.isSafeInteger(v.includedChars) &&
            v.includedChars > 0 &&
            Number.isSafeInteger(v.totalChars) &&
            v.totalChars >= v.includedChars &&
            v.truncated === v.includedChars < v.totalChars)) &&
        ((typeof v.noteId === "string" && v.sectionId === undefined) ||
          (typeof v.sectionId === "string" &&
            v.noteId === undefined &&
            Number.isInteger(v.startPage) &&
            v.startPage > 0 &&
            Number.isInteger(v.endPage) &&
            v.endPage >= v.startPage)),
    );
  } catch {
    return [];
  }
}
