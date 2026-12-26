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

export function noteRequestSectionIds(selection: NoteSelection): string[] {
  return selection.wholeBook ? [] : [...selection.sectionIds];
}

/** Match select_units in ai/notes.rs. A checked chapter includes its direct
 * children. Checking children individually never opts in to their parent's text. */
export function generationScope(
  sections: readonly NoteSection[],
  selection: NoteSelection,
) {
  const selected = new Set(selection.sectionIds);
  const units = sections.filter(({ id, parentId }) =>
    selection.wholeBook
      ? !parentId
      : selected.has(id) && !(parentId && selected.has(parentId)),
  );
  const ids = new Set(units.map((unit) => unit.id));
  const included = new Set(ids);
  const mixed = new Set<string>();
  for (const { id, parentId } of sections) {
    if (!parentId) continue;
    if (ids.has(parentId)) included.add(id);
    else if (ids.has(id)) mixed.add(parentId);
  }
  const children = included.size - units.length;
  const chapters = units.length > 0 && units.every((unit) => !unit.parentId);
  const noun = chapters ? "chapter" : "section";
  const summary =
    `${units.length} ${noun}${units.length === 1 ? "" : "s"}` +
    (children
      ? ` · Includes ${children} subsection${children === 1 ? "" : "s"}`
      : "");
  return { units, included, mixed, summary };
}

/** Removing an included child also removes its parent's own text. Retain the
 * other children explicitly so the server cannot include the unchecked one. */
export function selectionFromTree(
  sections: readonly NoteSection[],
  previous: ReadonlySet<string>,
  next: ReadonlySet<string>,
): string[] {
  const selected = new Set(next);
  for (const { id, parentId } of sections) {
    if (parentId && previous.has(id) && !next.has(id))
      selected.delete(parentId);
  }
  return sections
    .filter(({ id, parentId }) => {
      if (!selected.has(id)) return false;
      if (!parentId) return true;
      if (selected.has(parentId)) return false;
      return !previous.has(parentId) || next.has(parentId);
    })
    .map(({ id }) => id);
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
