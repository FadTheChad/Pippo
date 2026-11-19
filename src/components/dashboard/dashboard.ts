import { dateBucket } from "../../composables/useDate";

interface Listable {
  title: string;
  pinned: boolean;
  createdAt: number | null;
  updatedAt: number | null;
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** Height taken by the window chrome, masthead, list heading and footer. */
const CHROME = 400;
const ROW = 34;

function stamp(c: Listable) {
  return c.updatedAt ?? c.createdAt ?? 0;
}

function byRecency<T extends Listable>(items: T[]) {
  return [...items].sort((a, b) => stamp(b) - stamp(a));
}

/**
 * List rows that fit without scrolling; `reserved` is the height in pixels
 * already taken by other sections (the replying list).
 */
export function rowBudget(windowHeight: number, reserved = 0): number {
  return Math.min(
    10,
    Math.max(3, Math.floor((windowHeight - CHROME - reserved) / ROW)),
  );
}

/**
 * Pinned and recent chats for the dashboard. Side by side, each list gets the
 * full budget; stacked, they share it (the second heading costs a row) and
 * pinned keeps at least half when both have more than fits.
 */
export function pickLists<T extends Listable>(
  items: T[],
  opts: { rows: number; split: boolean },
): { pinned: T[]; recent: T[] } {
  const pinned = byRecency(items.filter((c) => c.pinned));
  const recent = byRecency(items.filter((c) => !c.pinned));
  const { rows, split } = opts;
  if (split || !pinned.length || !recent.length) {
    return { pinned: pinned.slice(0, rows), recent: recent.slice(0, rows) };
  }
  const shared = Math.max(2, rows - 1);
  const pinnedRows = Math.min(
    pinned.length,
    Math.max(shared - recent.length, Math.ceil(shared / 2)),
  );
  return {
    pinned: pinned.slice(0, pinnedRows),
    recent: recent.slice(0, shared - pinnedRows),
  };
}

/**
 * The newest words of a streaming reply on one line: markdown markers and
 * line breaks flattened, cut to `max` characters at a word boundary.
 */
export function replyTail(text: string, max = 90): string {
  const flat = text
    .replace(/[`*_#>|~]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
  if (flat.length <= max) return flat;
  const cut = flat.slice(-max);
  const space = cut.indexOf(" ");
  return space >= 0 && space < 16 ? cut.slice(space + 1) : cut;
}

/** Compact relative time: "now", "5m", "3h", "Yesterday", "Mon", "12 Mar". */
export function relativeTime(
  timestamp: number | null | undefined,
  now: Date = new Date(),
  locale?: string,
): string {
  if (timestamp == null) return "";
  const diff = now.getTime() - timestamp;
  if (diff < MINUTE) return "now";
  const bucket = dateBucket(timestamp, now);
  if (bucket === "Today") {
    return diff < HOUR
      ? `${Math.floor(diff / MINUTE)}m`
      : `${Math.floor(diff / HOUR)}h`;
  }
  if (bucket === "Yesterday") return "Yesterday";
  const date = new Date(timestamp);
  if (bucket === "Previous 7 days") {
    return date.toLocaleDateString(locale, { weekday: "short" });
  }
  return date.toLocaleDateString(locale, {
    day: "numeric",
    month: "short",
    year: date.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
}

/** Ctrl/Cmd-click and middle-click open a new tab, like a browser. */
export function wantsNewTab(e: MouseEvent | KeyboardEvent): boolean {
  return e.ctrlKey || e.metaKey || ("button" in e && e.button === 1);
}
