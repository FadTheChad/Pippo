export type DateBucket =
  | "Today"
  | "Yesterday"
  | "Previous 7 days"
  | "Previous 30 days"
  | "Older";

export const DATE_BUCKETS: DateBucket[] = [
  "Today",
  "Yesterday",
  "Previous 7 days",
  "Previous 30 days",
  "Older",
];

function startOfDay(now: Date, daysAgo = 0) {
  return new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() - daysAgo,
  ).getTime();
}

export function dateBucket(
  timestamp: number | null | undefined,
  now: Date = new Date(),
): DateBucket {
  if (timestamp == null) return "Older";
  if (timestamp >= startOfDay(now)) return "Today";
  if (timestamp >= startOfDay(now, 1)) return "Yesterday";
  if (timestamp >= startOfDay(now, 7)) return "Previous 7 days";
  if (timestamp >= startOfDay(now, 30)) return "Previous 30 days";
  return "Older";
}

interface Datable {
  pinned: boolean;
  createdAt: number | null;
  updatedAt: number | null;
}

export function groupByDate<T extends Datable>(
  items: T[],
  now: Date = new Date(),
): { label: string; items: T[] }[] {
  const pinned = items.filter((i) => i.pinned);
  const buckets = new Map<DateBucket, T[]>();
  for (const item of items) {
    if (item.pinned) continue;
    const bucket = dateBucket(item.updatedAt ?? item.createdAt, now);
    const group = buckets.get(bucket);
    if (group) group.push(item);
    else buckets.set(bucket, [item]);
  }
  const groups: { label: string; items: T[] }[] = [];
  if (pinned.length) groups.push({ label: "Pinned", items: pinned });
  for (const label of DATE_BUCKETS) {
    const list = buckets.get(label);
    if (list) groups.push({ label, items: list });
  }
  return groups;
}
