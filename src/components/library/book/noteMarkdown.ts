// Keep syntax that Tiptap can reinterpret out of the parser entirely. Even
// candidates must round-trip verbatim through the mounted editor before use.
const sourceSyntax =
  /[\\$`|<[\]\t\r]|^ {4}|^ {0,3}~~~|^ {0,3}---$|&(?:#\d+|#x[\da-f]+|[a-z]+);/im;

export function sourceReason(markdown: string) {
  // UEditor serializes the whole document for every input transaction.
  if (markdown.length > 100_000) return "Using Markdown for this long note.";
  if (sourceSyntax.test(markdown))
    return "Using Markdown to preserve formatting.";
}
