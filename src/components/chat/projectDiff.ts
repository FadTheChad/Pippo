import type { ProjectChange } from "../../bindings";

type Block = { kind: "context" | "removed" | "added"; text: string };

// Keep the terminator in each line so CRLF and final-newline edits are real changes.
function lines(text: string) {
  return text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
}

function display(line: string, prefix: string) {
  const visible = line.replaceAll("\r", "␍");
  return (
    prefix +
    visible +
    (line.endsWith("\n") ? "" : "\n\\ No newline at end of file\n")
  );
}

export function projectDiff({
  before,
  after,
}: Pick<ProjectChange, "before" | "after" | "path">): Block[] {
  const old = lines(before ?? "");
  const next = lines(after);
  const blocks: Block[] = [];
  let i = 0;
  let j = 0;
  let end = old.length;
  let limit = next.length;

  function context(from: number, to: number) {
    if (from === to) return;
    let text = "";
    for (let k = from; k < to; k++) {
      if (k === from + 3 && to - k > 4) {
        text += `… ${to - k - 3} unchanged lines …\n`;
        k = to - 3;
      }
      text += display(old[k], "  ");
    }
    blocks.push({ kind: "context", text });
  }

  function change(stop: number, until: number) {
    let removed = "";
    let added = "";
    while (i < stop) removed += display(old[i++], "- ");
    while (j < until) added += display(next[j++], "+ ");
    if (removed) blocks.push({ kind: "removed", text: removed });
    if (added) blocks.push({ kind: "added", text: added });
  }

  while (i < end && old[i] === next[i]) i++;
  j = i;
  while (end > i && limit > j && old[end - 1] === next[limit - 1]) {
    end--;
    limit--;
  }
  context(0, i);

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
      context(x, i);
    }
  }
  change(end, limit);
  context(end, old.length);
  return blocks;
}
