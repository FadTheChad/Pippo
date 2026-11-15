import { computed, ref, watch } from "vue";
import { type ConversationDto, commands } from "../bindings";
import { errorText } from "../transport";

export type { ConversationDto };

const conversations = ref<ConversationDto[]>([]);
const activeId = ref<string | null>(null);
const search = ref("");
const searchResults = ref<ConversationDto[] | null>(null);

const activeConversation = computed(
  () => conversations.value.find((c) => c.id === activeId.value) ?? null,
);

function sortList() {
  conversations.value = [...conversations.value].sort(
    (a, b) =>
      Number(b.pinned) - Number(a.pinned) ||
      (b.updatedAt ?? 0) - (a.updatedAt ?? 0),
  );
}

const visibleConversations = computed(() =>
  search.value.trim() && searchResults.value
    ? searchResults.value
    : conversations.value,
);

function fail(title: string, error: unknown) {
  useToast().add({
    title,
    description: errorText(error),
    color: "error",
  });
}

let timer: ReturnType<typeof setTimeout> | undefined;
watch(search, (q) => {
  clearTimeout(timer);
  const query = q.trim();
  if (!query) {
    searchResults.value = null;
    return;
  }
  timer = setTimeout(async () => {
    const r = await commands.searchConversations(query);
    if (search.value.trim() !== query) return;
    if (r.status === "ok") searchResults.value = r.data;
    else fail("Search failed", r.error);
  }, 200);
});

function patch(id: string, p: Partial<ConversationDto>) {
  const apply = (c: ConversationDto) => (c.id === id ? { ...c, ...p } : c);
  conversations.value = conversations.value.map(apply);
  if (searchResults.value) searchResults.value = searchResults.value.map(apply);
}

async function create() {
  const r = await commands.createConversation();
  if (r.status === "error") {
    fail("Could not create chat", r.error);
    return null;
  }
  conversations.value.unshift(r.data);
  sortList();
  activeId.value = r.data.id;
  return r.data;
}

async function load() {
  const r = await commands.listConversations();
  if (r.status === "error") {
    fail("Could not load chats", r.error);
    return;
  }
  conversations.value = r.data;
  if (r.data.length === 0) await create();
  else if (!activeId.value) activeId.value = r.data[0].id;
}

function select(id: string) {
  activeId.value = id;
}

async function rename(id: string, title: string) {
  const t = title.trim();
  if (!t) return;
  const r = await commands.renameConversation(id, t);
  if (r.status === "error") fail("Could not rename", r.error);
  else patch(id, { title: t });
}

async function togglePin(id: string) {
  const c = conversations.value.find((x) => x.id === id);
  if (!c) return;
  const pinned = !c.pinned;
  const r = await commands.setConversationPinned(id, pinned);
  if (r.status === "error") fail("Could not update pin", r.error);
  else {
    patch(id, { pinned });
    sortList();
  }
}

async function remove(id: string) {
  const r = await commands.deleteConversation(id);
  if (r.status === "error") {
    fail("Could not delete", r.error);
    return;
  }
  const idx = conversations.value.findIndex((c) => c.id === id);
  conversations.value = conversations.value.filter((c) => c.id !== id);
  if (searchResults.value)
    searchResults.value = searchResults.value.filter((c) => c.id !== id);
  if (activeId.value !== id) return;
  const next =
    conversations.value[Math.min(idx, conversations.value.length - 1)];
  if (next) activeId.value = next.id;
  else {
    activeId.value = null;
    await create();
  }
}

function slugify(s: string) {
  return (
    s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 60) || "chat"
  );
}

async function exportMarkdown(id: string) {
  const r = await commands.exportConversation(id);
  if (r.status === "error") {
    fail("Export failed", r.error);
    return;
  }
  const title = conversations.value.find((c) => c.id === id)?.title ?? "chat";
  const url = URL.createObjectURL(
    new Blob([r.data], { type: "text/markdown;charset=utf-8" }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = `${slugify(title)}.md`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function applyTitle(id: string, title: string) {
  patch(id, { title });
}

function touch(id: string) {
  patch(id, { updatedAt: Date.now() });
  sortList();
}

export function useConversations() {
  return {
    conversations,
    activeId,
    activeConversation,
    search,
    visibleConversations,
    load,
    create,
    select,
    rename,
    togglePin,
    remove,
    exportMarkdown,
    applyTitle,
    touch,
  };
}
