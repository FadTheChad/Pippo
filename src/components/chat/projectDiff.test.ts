import { expect, it } from "vitest";
import { projectDiff } from "./projectDiff";

function diff(before: string | null, after: string) {
  return projectDiff({ path: "index.html", before, after });
}
it("keeps old and new line numbers aligned across separate changes", () => {
  const rows = diff(
    "start\nsame\nold\nsame\nend\n",
    "start\nsame\nnew\nsame\nextra\nend\n",
  );
  expect(rows.map((r) => [r.text, r.old, r.next])).toEqual([
    ["start", 0, 0],
    ["same", 1, 1],
    ["old", 2, undefined],
    ["new", undefined, 2],
    ["same", 3, 3],
    ["extra", undefined, 4],
    ["end", 4, 5],
  ]);
});
it("marks an actual ending change but not a replacement within a line", () => {
  expect(diff("abc", "def").map((r) => r.ending)).toEqual([
    undefined,
    undefined,
  ]);
  expect(diff("x\r\n", "x").map((r) => r.ending)).toEqual([
    "CRLF",
    "No final newline",
  ]);
  expect(diff("a\n", "").map((r) => r.kind)).toEqual(["removed"]);
  expect(diff(null, "x\n\n").map((r) => r.text)).toEqual(["x", ""]);
});
it("keeps neighboring rows and real coordinates on either side of a folded gap", () => {
  const lines = Array.from({ length: 50 }, (_, i) => String(i));
  const before = lines.join("\n");
  lines[30] = "test";
  const rows = diff(before, lines.join("\n"));
  expect(rows.filter((r) => r.kind === "context").map((r) => r.next)).toEqual([
    27, 28, 29, 31, 32, 33,
  ]);
  expect(rows.filter((r) => r.kind === "gap").map((r) => r.text)).toEqual([
    "27",
    "16",
  ]);
});
it("keeps both sides of a large rewrite intact", () => {
  const rows = diff("a\n".repeat(1200), "b\n".repeat(1200));
  expect(
    rows
      .filter((r) => r.kind === "removed")
      .map((r) => r.text)
      .join(""),
  ).toBe("a".repeat(1200));
  expect(
    rows
      .filter((r) => r.kind === "added")
      .map((r) => r.text)
      .join(""),
  ).toBe("b".repeat(1200));
});
