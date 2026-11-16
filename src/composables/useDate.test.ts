import { describe, expect, it } from "vitest";
import { dateBucket, groupByDate } from "./useDate";

const now = new Date(2025, 2, 10, 15, 30);
const at = (y: number, m: number, d: number, h = 0, min = 0, s = 0, ms = 0) =>
  new Date(y, m, d, h, min, s, ms).getTime();

describe("dateBucket", () => {
  it("treats local midnight as the start of today", () => {
    expect(dateBucket(at(2025, 2, 10, 0, 0), now)).toBe("Today");
    expect(dateBucket(at(2025, 2, 9, 23, 59, 59, 999), now)).toBe("Yesterday");
  });

  it("puts future timestamps in today", () => {
    expect(dateBucket(at(2025, 2, 12), now)).toBe("Today");
  });

  it("uses calendar days, not 24h blocks, around DST changes", () => {
    const afterDst = new Date(2025, 2, 10, 12);
    expect(dateBucket(at(2025, 2, 9, 0, 0), afterDst)).toBe("Yesterday");
    expect(dateBucket(at(2025, 2, 8, 23, 30), afterDst)).toBe(
      "Previous 7 days",
    );
  });

  it("handles month boundaries", () => {
    const first = new Date(2025, 2, 1, 9);
    expect(dateBucket(at(2025, 1, 28, 18), first)).toBe("Yesterday");
    expect(dateBucket(at(2025, 1, 22), first)).toBe("Previous 7 days");
  });

  it("buckets older dates", () => {
    expect(dateBucket(at(2025, 2, 3, 0, 0), now)).toBe("Previous 7 days");
    expect(dateBucket(at(2025, 2, 2, 23, 59), now)).toBe("Previous 30 days");
    expect(dateBucket(at(2025, 1, 8, 0, 0), now)).toBe("Previous 30 days");
    expect(dateBucket(at(2025, 1, 7, 23, 59), now)).toBe("Older");
    expect(dateBucket(null, now)).toBe("Older");
  });
});

describe("groupByDate", () => {
  it("puts pinned first and drops empty groups", () => {
    const item = (id: string, pinned: boolean, t: number | null) => ({
      id,
      pinned,
      createdAt: t,
      updatedAt: t,
    });
    const groups = groupByDate(
      [
        item("a", false, at(2025, 2, 10, 9)),
        item("b", true, at(2025, 0, 1)),
        item("c", false, at(2025, 2, 9, 9)),
        item("d", false, null),
      ],
      now,
    );
    expect(groups.map((g) => g.label)).toEqual([
      "Pinned",
      "Today",
      "Yesterday",
      "Older",
    ]);
    expect(groups[0].items.map((i) => i.id)).toEqual(["b"]);
  });
});
