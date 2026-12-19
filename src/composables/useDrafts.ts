const drafts = new Map<string, string>();
const positions = new Map<string, number>();

const prefix = "pippo:chat-draft:";
function get(id: string) {
  const text = drafts.get(id);
  if (text !== undefined || id.startsWith("new:")) return text ?? "";
  try {
    return localStorage.getItem(prefix + id) ?? "";
  } catch {
    return "";
  }
}
function set(id: string, text: string) {
  if (text) drafts.set(id, text);
  else drafts.delete(id);
  if (id.startsWith("new:")) return;
  try {
    if (text) localStorage.setItem(prefix + id, text);
    else localStorage.removeItem(prefix + id);
  } catch {
    // Keep the in-memory draft available across tab switches.
  }
}
function forget(id: string) {
  set(id, "");
  positions.delete(id);
}

export function useDrafts() {
  return {
    get,
    set,
    forget,
    position: (id: string) => positions.get(id),
    savePosition: (id: string, position: number | undefined) => {
      if (position === undefined) positions.delete(id);
      else positions.set(id, position);
    },
  };
}
