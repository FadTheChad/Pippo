import { describe, expect, it } from "vitest";
import {
  generationScope,
  type NoteSelection,
  noteProgressText,
  noteRequestSectionIds,
  selectionFromTree,
  toggleWholeBook,
} from "./notes";

const sections = [
  { id: "c1", parentId: null, position: 0 },
  { id: "c1a", parentId: "c1", position: 1 },
  { id: "c1b", parentId: "c1", position: 2 },
  { id: "c2", parentId: null, position: 3 },
];
const empty: NoteSelection = { wholeBook: false, sectionIds: [] };

describe("whole-book selection", () => {
  it("sends an empty id list and checks every section", () => {
    const selection = toggleWholeBook(empty, true);
    expect(noteRequestSectionIds(selection)).toEqual([]);
    const scope = generationScope(sections, selection);
    expect(scope.included).toEqual(new Set(["c1", "c1a", "c1b", "c2"]));
    expect(scope.summary).toBe("2 chapters · Includes 2 subsections");
  });

  it("restores the previous section selection when switched off", () => {
    const picked = { wholeBook: false, sectionIds: ["c1a"] };
    const whole = toggleWholeBook(picked, true);
    expect(toggleWholeBook(whole, false)).toEqual(picked);
  });
});

describe("parent and child selection", () => {
  it("shows implicit subsections and excludes an unchecked subsection from provider input", () => {
    const scope = generationScope(sections, {
      wholeBook: false,
      sectionIds: ["c1"],
    });
    expect(scope.summary).toBe("1 chapter · Includes 2 subsections");
    expect([...scope.included]).toEqual(["c1", "c1a", "c1b"]);
    const sectionIds = selectionFromTree(
      sections,
      scope.included,
      new Set(["c1", "c1b"]),
    );
    expect(sectionIds).toEqual(["c1b"]);
    const narrowed = generationScope(sections, {
      wholeBook: false,
      sectionIds,
    });
    expect([...narrowed.included]).toEqual(["c1b"]);
    expect(narrowed.mixed.has("c1")).toBe(true);
    expect(
      selectionFromTree(sections, scope.included, new Set(["c1a", "c1b"])),
    ).toEqual([]);
  });

  it("doesn't add parent text when every child was individually checked", () => {
    const sectionIds = selectionFromTree(
      sections,
      new Set(["c1a"]),
      new Set(["c1a", "c1b"]),
    );
    expect(sectionIds).toEqual(["c1a", "c1b"]);
    const scope = generationScope(sections, { wholeBook: false, sectionIds });
    expect(scope.summary).toBe("2 sections");
    expect(scope.mixed.has("c1")).toBe(true);
    expect(
      selectionFromTree(
        sections,
        scope.included,
        new Set(["c1", "c1a", "c1b"]),
      ),
    ).toEqual(["c1"]);
  });
  it("returns request ids in reading order and ignores unknown ids", () => {
    const selection = {
      wholeBook: false,
      sectionIds: ["c2", "missing", "c1a"],
    };
    expect(generationScope(sections, selection).units.map((s) => s.id)).toEqual(
      ["c1a", "c2"],
    );
    expect(noteRequestSectionIds(selection)).toEqual(["c2", "missing", "c1a"]);
  });
});

describe("noteProgressText", () => {
  it("turns a zero-based event index into visible progress", () => {
    expect(
      noteProgressText({ sectionId: "c1b", title: "Beta", index: 1, total: 7 }),
    ).toBe("2 of 7");
  });

  it("shows thinking alongside the current section count", () => {
    expect(
      noteProgressText(
        { sectionId: "c1", title: "Alpha", index: 0, total: 3 },
        "thinking",
      ),
    ).toBe("Thinking · 1 of 3");
  });

  it("handles the period before the first section", () => {
    expect(noteProgressText(null)).toBe("Preparing");
    expect(
      noteProgressText({ sectionId: "", title: "", index: 0, total: 0 }),
    ).toBe("Preparing");
  });
});
