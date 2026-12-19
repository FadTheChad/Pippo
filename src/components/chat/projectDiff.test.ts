import { expect, it } from "vitest";
import { projectDiff } from "./projectDiff";

function diff(before: string | null, after: string) {
  return projectDiff({ path: "README.md", before, after });
}

it("keeps separated edits in order and distinguishes repeated lines", () => {
  expect(
    diff(
      "start\nsame\nold\nsame\nend\n",
      "start\nsame\nnew\nsame\nextra\nend\n",
    ),
  ).toEqual([
    { kind: "context", text: "  start\n  same\n" },
    { kind: "removed", text: "- old\n" },
    { kind: "added", text: "+ new\n" },
    { kind: "context", text: "  same\n" },
    { kind: "added", text: "+ extra\n" },
    { kind: "context", text: "  end\n" },
  ]);
});

it("makes line endings, blank lines and a missing final newline visible", () => {
  expect(diff("x\r\n\n", "x")).toEqual([
    { kind: "removed", text: "- x␍\n- \n" },
    { kind: "added", text: "+ x\n\\ No newline at end of file\n" },
  ]);
});

it("shows newly created text and complete removal, without inventing an empty line", () => {
  expect(diff(null, "<b>keep literal</b>\n")).toEqual([
    { kind: "added", text: "+ <b>keep literal</b>\n" },
  ]);
  expect(diff("a\n", "")).toEqual([{ kind: "removed", text: "- a\n" }]);
});

it("never truncates either side of a large replacement", () => {
  expect(diff("a\n".repeat(1200), "b\n".repeat(1200))).toEqual([
    { kind: "removed", text: "- a\n".repeat(1200) },
    { kind: "added", text: "+ b\n".repeat(1200) },
  ]);
});
