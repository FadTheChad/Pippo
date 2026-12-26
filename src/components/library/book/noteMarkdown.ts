// Keep syntax that Tiptap can reinterpret out of the parser entirely. Even
// candidates must round-trip verbatim through the mounted editor before use.
const sourceSyntax =
  /[`<\t\r]|\\(?:[^a-z]|$)|\$\$|\$[^$\n]+\$|\[[^\]\n]*\](?:\(|\[|:)|^ *[-*+] \[[ x]\]|^ {0,3}\|? *:?-+:? *\||^ {4}|^ {0,3}~~~|^ {0,3}---$|&(?:#\d+|#x[\da-f]+|[a-z]+);/im;

// DOM textarea selection offsets count CRLF as one character.
export function textOffset(source: string, offset: number) {
  return source.slice(0, offset).replace(/\r\n/g, "\n").length;
}
export function sourceReason(markdown: string) {
  // UEditor serializes the whole document for every input transaction.
  if (markdown.length > 100_000) return "Using Markdown for this long note.";
  if (sourceSyntax.test(markdown))
    return "Using Markdown to preserve formatting.";
}
