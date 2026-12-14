export type NoteSection = {
  id: string;
  parentId?: string | null;
  position?: number | null;
};

export type NoteSelection = {
  wholeBook: boolean;
  sectionIds: string[];
};

export type NotePhase = "waiting" | "thinking" | "writing";

export type NoteProgress = {
  sectionId: string;
  title: string;
  /** Zero-based, matching NoteEvent.sectionStarted. */
  index: number;
  total: number;
};

export function toggleWholeBook(
  selection: NoteSelection,
  wholeBook: boolean,
): NoteSelection {
  return { ...selection, wholeBook };
}

function orderedIds(
  sections: readonly NoteSection[],
  ids: ReadonlySet<string>,
) {
  return [...sections]
    .sort((a, b) => (a.position ?? 0) - (b.position ?? 0))
    .filter((section) => ids.has(section.id))
    .map((section) => section.id);
}

/** Ids represented by the UI selection; whole-book requests still send []. */
export function effectiveSectionIds(
  sections: readonly NoteSection[],
  selection: NoteSelection,
): string[] {
  if (selection.wholeBook)
    return orderedIds(sections, new Set(sections.map((s) => s.id)));
  const valid = new Set(sections.map((section) => section.id));
  return orderedIds(
    sections,
    new Set(selection.sectionIds.filter((id) => valid.has(id))),
  );
}

export function noteRequestSectionIds(selection: NoteSelection): string[] {
  return selection.wholeBook ? [] : [...selection.sectionIds];
}

export function selectionCount(
  sections: readonly NoteSection[],
  selection: NoteSelection,
): number {
  return effectiveSectionIds(sections, selection).length;
}

export function noteProgressText(
  progress: NoteProgress | null | undefined,
  phase?: NotePhase,
) {
  if (!progress || progress.total < 1) return "Preparing";
  const current = Math.min(progress.total, Math.max(1, progress.index + 1));
  const count = `${current} of ${progress.total}`;
  return phase === "thinking" ? `Thinking · ${count}` : count;
}
