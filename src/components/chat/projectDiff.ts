import type { ProjectChange } from "../../bindings";

export type SourceView = Pick<ProjectChange, "before" | "after" | "path"> & {
  startLine?: number;
  excerpt?: boolean;
  truncated?: boolean;
};
type Row = {
  kind: "context" | "removed" | "added" | "gap";
  old?: number;
  next?: number;
  text: string;
  ending?: string;
};

// Keep the terminator in each line so CRLF and final-newline edits are real changes.
function lines(text: string) {
  return text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
}

export function projectDiff({ before, after }: SourceView) {
  const old = lines(before ?? "");
  const next = lines(after);
  const rows: Row[] = [];
  // A partial passage is not a file. Mark line endings only when they actually change.
  const ending = (line: string) =>
    line.endsWith("\r\n")
      ? "CRLF"
      : line.endsWith("\n")
        ? "LF"
        : "No final newline";
  const eofChange =
    old.length &&
    next.length &&
    ending(old[old.length - 1]) !== ending(next[next.length - 1]);
  const formatChange =
    before != null && before.includes("\r\n") !== after.includes("\r\n");
  function push(kind: Row["kind"], line: string, x?: number, y?: number) {
    const last = x === old.length - 1 || y === next.length - 1;
    const marker =
      kind !== "context" &&
      ((last && eofChange) || (line.endsWith("\r\n") && formatChange))
        ? ending(line)
        : undefined;
    rows.push({
      kind,
      old: x,
      next: y,
      text: line.replace(/\r?\n$/, "").replaceAll("\r", "␍"),
      ending: marker,
    });
  }
  let i = 0;
  let j = 0;
  let end = old.length;
  let limit = next.length;

  function context(from: number, to: number, offset: number) {
    const left = from === 0 ? 0 : 3;
    const right = to === old.length && to + offset === next.length ? 0 : 3;
    for (let k = from; k < to; k++) {
      if (k === from + left && to - k > right + 1) {
        rows.push({ kind: "gap", text: String(to - k - right) });
        k = to - right;
        if (k === to) break;
      }
      push("context", old[k], k, k + offset);
    }
  }
  function change(stop: number, until: number) {
    while (i < stop) {
      push("removed", old[i], i);
      i++;
    }
    while (j < until) {
      push("added", next[j], undefined, j);
      j++;
    }
  }

  while (i < end && old[i] === next[i]) i++;
  j = i;
  while (end > i && limit > j && old[end - 1] === next[limit - 1]) {
    end--;
    limit--;
  }
  context(0, i, 0);

  // Bound the longest-common-subsequence table to 4 MiB. Larger rewrites
  // show the entire changed region as a replacement, never a truncated diff.
  const width = limit - j + 1;
  const size = (end - i + 1) * width;
  if (i < end && j < limit && size <= 1_000_000) {
    const lengths = new Uint32Array(size);
    const at = (x: number, y: number) => (end - x) * width + limit - y;
    for (let x = end - 1; x >= i; x--) {
      for (let y = limit - 1; y >= j; y--) {
        lengths[at(x, y)] =
          old[x] === next[y]
            ? 1 + lengths[at(x + 1, y + 1)]
            : Math.max(lengths[at(x + 1, y)], lengths[at(x, y + 1)]);
      }
    }
    while (i < end && j < limit) {
      let x = i;
      let y = j;
      while (x < end && y < limit && old[x] !== next[y]) {
        if (lengths[at(x + 1, y)] >= lengths[at(x, y + 1)]) x++;
        else y++;
      }
      change(x, y);
      while (i < end && j < limit && old[i] === next[j]) {
        i++;
        j++;
      }
      context(x, i, j - i);
    }
  }
  change(end, limit);
  context(end, old.length, limit - end);
  return rows;
}
