import { describe, expect, it } from "vitest";
import {
  pickLists,
  relativeTime,
  replyTail,
  rowBudget,
  wantsNewTab,
} from "./dashboard";

const now = new Date(2025, 2, 10, 15, 30);
const at = (d: number, h = 12, min = 0) =>
  new Date(2025, 2, d, h, min).getTime();

const chat = (id: string, pinned: boolean, t: number, created = t - 1) => ({
  id,
  title: id,
  pinned,
  createdAt: created,
  updatedAt: t,
});

describe("pickLists", () => {
  const items = [
    chat("p1", true, at(1)),
    chat("p2", true, at(5)),
    chat("p3", true, at(3)),
    chat("r1", false, at(9)),
    chat("r2", false, at(10)),
    chat("r3", false, at(8)),
    chat("r4", false, at(7)),
  ];
  const ids = (l: { id: string }[]) => l.map((c) => c.id);

  it("sorts by recency", () => {
    const { pinned, recent } = pickLists(items, { rows: 10, split: true });
    expect(ids(pinned)).toEqual(["p2", "p3", "p1"]);
    expect(ids(recent)).toEqual(["r2", "r1", "r3", "r4"]);
  });

  it("gives each column the full budget when split", () => {
    const { pinned, recent } = pickLists(items, { rows: 2, split: true });
    expect(ids(pinned)).toEqual(["p2", "p3"]);
    expect(ids(recent)).toEqual(["r2", "r1"]);
  });

  it("shares the budget when stacked, minus a row for the second heading", () => {
    const { pinned, recent } = pickLists(items, { rows: 5, split: false });
    expect(pinned.length + recent.length).toBe(4);
    expect(ids(pinned)).toEqual(["p2", "p3"]);
    expect(ids(recent)).toEqual(["r2", "r1"]);
  });

  it("lets recent fill what pinned leaves", () => {
    const few = [chat("p", true, at(1)), ...items.slice(3, 7)];
    const { pinned, recent } = pickLists(few, { rows: 6, split: false });
    expect(ids(pinned)).toEqual(["p"]);
    expect(recent).toHaveLength(4);
  });

  it("uses the whole budget for a single list", () => {
    const { pinned, recent } = pickLists(items.slice(3), {
      rows: 3,
      split: false,
    });
    expect(pinned).toEqual([]);
    expect(ids(recent)).toEqual(["r2", "r1", "r3"]);
  });
});

describe("rowBudget", () => {
  it("clamps to a sensible range", () => {
    expect(rowBudget(400)).toBe(3);
    expect(rowBudget(700)).toBe(8);
    expect(rowBudget(2000)).toBe(10);
  });

  it("gives up the height other sections reserve", () => {
    expect(rowBudget(700, 136)).toBe(4);
    expect(rowBudget(700, 1000)).toBe(3);
  });
});

describe("replyTail", () => {
  it("flattens markdown and line breaks", () => {
    expect(replyTail("## Plan\n\n- **one**\n- `two`")).toBe("Plan - one - two");
  });

  it("keeps the newest words, cut at a word boundary", () => {
    const text = `${"older words ".repeat(20)}and the newest ones`;
    const tail = replyTail(text, 30);
    expect(tail.endsWith("and the newest ones")).toBe(true);
    expect(tail.length).toBeLessThanOrEqual(30);
    expect(tail.startsWith(" ")).toBe(false);
    expect(text).toContain(tail);
  });
});

describe("relativeTime", () => {
  it("formats by distance", () => {
    expect(relativeTime(null, now)).toBe("");
    expect(relativeTime(at(10, 15, 29) + 30_000, now)).toBe("now");
    expect(relativeTime(at(10, 15, 5), now)).toBe("25m");
    expect(relativeTime(at(10, 9), now)).toBe("6h");
    expect(relativeTime(at(9, 23), now)).toBe("Yesterday");
    expect(relativeTime(at(6), now, "en-US")).toBe("Thu");
    expect(relativeTime(at(1), now, "en-GB")).toBe("1 Mar");
    expect(relativeTime(new Date(2024, 11, 24).getTime(), now, "en-GB")).toBe(
      "24 Dec 2024",
    );
  });
});

describe("wantsNewTab", () => {
  const ev = (o: Partial<MouseEvent>) =>
    ({ ctrlKey: false, metaKey: false, button: 0, ...o }) as MouseEvent;
  it("detects modifier and middle clicks", () => {
    expect(wantsNewTab(ev({}))).toBe(false);
    expect(wantsNewTab(ev({ ctrlKey: true }))).toBe(true);
    expect(wantsNewTab(ev({ metaKey: true }))).toBe(true);
    expect(wantsNewTab(ev({ button: 1 }))).toBe(true);
  });
});
