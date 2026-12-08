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

export function exportFileName(title: string, extension: string) {
  const base = title.replace(/[<>:"/\\|?*]/g, "-").trim();
  return `${base || "notes"}.${extension}`;
}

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

function descendants(sections: readonly NoteSection[], id: string) {
  const result = new Set<string>([id]);
  let changed = true;
  while (changed) {
    changed = false;
    for (const section of sections) {
      if (
        section.parentId &&
        result.has(section.parentId) &&
        !result.has(section.id)
      ) {
        result.add(section.id);
        changed = true;
      }
    }
  }
  return result;
}

/** Keeps parent and child checkboxes in sync, in reading order. */
export function toggleSection(
  sections: readonly NoteSection[],
  selection: NoteSelection,
  id: string,
  checked: boolean,
): NoteSelection {
  const byId = new Map(sections.map((section) => [section.id, section]));
  if (!byId.has(id)) return { ...selection, wholeBook: false };

  const picked = new Set(
    selection.sectionIds.filter((sectionId) => byId.has(sectionId)),
  );
  const affected = descendants(sections, id);
  for (const sectionId of affected) {
    if (checked) picked.add(sectionId);
    else picked.delete(sectionId);
  }

  // Work upwards so a fully checked set of children checks its parent.
  const byDepth = new Map<string, number>();
  const depth = (sectionId: string): number => {
    const cached = byDepth.get(sectionId);
    if (cached !== undefined) return cached;
    const parentId = byId.get(sectionId)?.parentId;
    const value = parentId && byId.has(parentId) ? depth(parentId) + 1 : 0;
    byDepth.set(sectionId, value);
    return value;
  };
  const parents = [...new Set(sections.map((section) => section.parentId))]
    .filter((parentId): parentId is string => !!parentId && byId.has(parentId))
    .sort((a, b) => depth(b) - depth(a));

  for (const parentId of parents) {
    const children = sections.filter(
      (section) => section.parentId === parentId,
    );
    if (children.length && children.every((child) => picked.has(child.id))) {
      picked.add(parentId);
    } else {
      picked.delete(parentId);
    }
  }

  return {
    wholeBook: false,
    sectionIds: orderedIds(sections, picked),
  };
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
