import { describe, expect, it } from "vitest";
import {
  effectiveSectionIds,
  exportFileName,
  type NoteSelection,
  noteProgressText,
  noteRequestSectionIds,
  selectionCount,
  toggleSection,
  toggleWholeBook,
} from "./notes";

const sections = [
  { id: "c1", parentId: null, position: 0 },
  { id: "c1a", parentId: "c1", position: 1 },
  { id: "c1b", parentId: "c1", position: 2 },
  { id: "c2", parentId: null, position: 3 },
];
const empty: NoteSelection = { wholeBook: false, sectionIds: [] };

describe("exportFileName", () => {
  it("replaces illegal filename characters", () => {
    expect(exportFileName('a<>:"/\\|?*b', "pdf")).toBe("a---------b.pdf");
  });

  it("uses notes for empty or whitespace-only titles", () => {
    expect(exportFileName("", "md")).toBe("notes.md");
    expect(exportFileName("   ", "pdf")).toBe("notes.pdf");
  });

  it("trims the title before adding the extension", () => {
    expect(exportFileName("  Close reading  ", "md")).toBe("Close reading.md");
  });
});

describe("whole-book selection", () => {
  it("sends an empty id list and checks every section", () => {
    const selection = toggleWholeBook(empty, true);
    expect(noteRequestSectionIds(selection)).toEqual([]);
    expect(effectiveSectionIds(sections, selection)).toEqual([
      "c1",
      "c1a",
      "c1b",
      "c2",
    ]);
    expect(selectionCount(sections, selection)).toBe(4);
  });

  it("restores the previous section selection when switched off", () => {
    const picked = toggleSection(sections, empty, "c1a", true);
    const whole = toggleWholeBook(picked, true);
    expect(toggleWholeBook(whole, false)).toEqual(picked);
  });
});

describe("parent and child selection", () => {
  it("checking a parent checks all of its children", () => {
    expect(toggleSection(sections, empty, "c1", true).sectionIds).toEqual([
      "c1",
      "c1a",
      "c1b",
    ]);
  });

  it("unchecking a parent clears its children", () => {
    const picked = toggleSection(sections, empty, "c1", true);
    expect(toggleSection(sections, picked, "c1", false).sectionIds).toEqual([]);
  });

  it("checking every child checks the parent", () => {
    const one = toggleSection(sections, empty, "c1a", true);
    expect(one.sectionIds).toEqual(["c1a"]);
    const all = toggleSection(sections, one, "c1b", true);
    expect(all.sectionIds).toEqual(["c1", "c1a", "c1b"]);
  });

  it("unchecking a child unchecks its parent but keeps its siblings", () => {
    const picked = toggleSection(sections, empty, "c1", true);
    expect(toggleSection(sections, picked, "c1a", false).sectionIds).toEqual([
      "c1b",
    ]);
  });

  it("returns request ids in reading order and ignores unknown ids", () => {
    const selection = {
      wholeBook: false,
      sectionIds: ["c2", "missing", "c1a"],
    };
    expect(effectiveSectionIds(sections, selection)).toEqual(["c1a", "c2"]);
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
