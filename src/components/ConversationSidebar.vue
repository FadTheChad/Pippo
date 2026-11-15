<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import {
  type ConversationDto,
  useConversations,
} from "../composables/useConversations";

const emit = defineEmits<{ "open-settings": [] }>();

const {
  activeId,
  search,
  visibleConversations,
  create,
  select,
  rename,
  togglePin,
  remove,
  exportMarkdown,
} = useConversations();

const searchInput = ref<{ inputRef?: HTMLInputElement } | null>(null);
const editingId = ref<string | null>(null);
const editTitle = ref("");
const deleteTarget = ref<ConversationDto | null>(null);
const deleteOpen = ref(false);

const isMac =
  typeof navigator !== "undefined" && /mac/i.test(navigator.platform);
const mod = isMac ? "⌘" : "Ctrl";

defineShortcuts({
  meta_k: { usingInput: true, handler: focusSearch },
  meta_n: { usingInput: true, handler: () => create() },
});

function focusSearch() {
  searchInput.value?.inputRef?.focus();
}

const GROUPS = ["Pinned", "Today", "Yesterday", "Previous 7 days", "Older"];

const groups = computed(() => {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const today = start.getTime();
  const day = 86_400_000;
  const map = new Map<string, ConversationDto[]>();
  for (const c of visibleConversations.value) {
    const t = c.updatedAt ?? c.createdAt ?? 0;
    const g = c.pinned
      ? "Pinned"
      : t >= today
        ? "Today"
        : t >= today - day
          ? "Yesterday"
          : t >= today - 7 * day
            ? "Previous 7 days"
            : "Older";
    map.set(g, [...(map.get(g) ?? []), c]);
  }
  return GROUPS.filter((g) => map.has(g)).map((g) => ({
    label: g,
    items: map.get(g) ?? [],
  }));
});

function startRename(c: ConversationDto) {
  editingId.value = c.id;
  editTitle.value = c.title;
  nextTick(() => {
    const el = document.querySelector<HTMLInputElement>(
      "[data-rename-input] input",
    );
    el?.focus();
    el?.select();
  });
}

async function commitRename() {
  const id = editingId.value;
  if (!id) return;
  editingId.value = null;
  await rename(id, editTitle.value);
}

function askDelete(c: ConversationDto) {
  deleteTarget.value = c;
  deleteOpen.value = true;
}

async function confirmDelete() {
  const c = deleteTarget.value;
  deleteOpen.value = false;
  if (c) await remove(c.id);
}

function menu(c: ConversationDto) {
  return [
    [
      {
        label: "Rename",
        icon: "i-lucide-pencil",
        onSelect: () => startRename(c),
      },
      {
        label: c.pinned ? "Unpin" : "Pin",
        icon: c.pinned ? "i-lucide-pin-off" : "i-lucide-pin",
        onSelect: () => togglePin(c.id),
      },
      {
        label: "Export as Markdown",
        icon: "i-lucide-download",
        onSelect: () => exportMarkdown(c.id),
      },
    ],
    [
      {
        label: "Delete",
        icon: "i-lucide-trash-2",
        color: "error" as const,
        onSelect: () => askDelete(c),
      },
    ],
  ];
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-3 p-3 text-sm">
    <div class="flex items-center gap-2 px-1">
      <div
        class="flex size-7 items-center justify-center rounded-md bg-primary text-inverted"
      >
        <UIcon name="i-lucide-sparkles" class="size-4" />
      </div>
      <span class="text-base font-semibold tracking-tight">Pippo</span>
    </div>

    <UButton
      color="primary"
      icon="i-lucide-square-pen"
      label="New chat"
      block
      @click="create()"
    >
      <template #trailing>
        <UKbd :value="isMac ? 'meta' : 'ctrl'" size="sm" />
        <UKbd value="N" size="sm" />
      </template>
    </UButton>

    <UInput
      ref="searchInput"
      v-model="search"
      icon="i-lucide-search"
      :placeholder="`Search (${mod}+K)`"
      size="sm"
      variant="subtle"
      class="w-full"
    >
      <template v-if="search" #trailing>
        <UButton
          color="neutral"
          variant="link"
          size="xs"
          icon="i-lucide-x"
          aria-label="Clear search"
          @click="search = ''"
        />
      </template>
    </UInput>

    <div class="-mx-1 min-h-0 flex-1 overflow-y-auto px-1">
      <p v-if="!groups.length" class="px-2 py-6 text-center text-xs text-muted">
        {{
          search.trim() ? `No results for “${search.trim()}”` : "No chats yet"
        }}
      </p>
      <section v-for="g in groups" :key="g.label" class="mb-3">
        <h3 class="px-2 pb-1 text-xs font-medium text-muted">{{ g.label }}</h3>
        <ul class="flex flex-col gap-0.5">
          <li v-for="c in g.items" :key="c.id">
            <div
              v-if="editingId === c.id"
              data-rename-input
              class="px-1 py-0.5"
            >
              <UInput
                v-model="editTitle"
                size="sm"
                class="w-full"
                @keydown.enter.prevent="commitRename"
                @keydown.esc.prevent="editingId = null"
                @blur="commitRename"
              />
            </div>
            <!-- biome-ignore lint/a11y/useSemanticElements: row contains a nested button -->
            <div
              v-else
              class="group flex cursor-pointer items-center gap-1 rounded-md px-2 py-1.5 transition-colors"
              :class="
                c.id === activeId
                  ? 'bg-elevated text-highlighted'
                  : 'text-default hover:bg-elevated/60'
              "
              role="button"
              tabindex="0"
              @click="select(c.id)"
              @keydown.enter.self="select(c.id)"
              @dblclick="startRename(c)"
            >
              <UIcon
                v-if="c.pinned"
                name="i-lucide-pin"
                class="size-3.5 shrink-0 text-primary"
              />
              <span class="min-w-0 flex-1 truncate">{{
                c.title || "Untitled"
              }}</span>
              <UDropdownMenu :items="menu(c)" :content="{ align: 'start' }">
                <UButton
                  color="neutral"
                  variant="ghost"
                  size="xs"
                  icon="i-lucide-ellipsis"
                  aria-label="Chat actions"
                  class="shrink-0 opacity-0 transition-opacity focus-visible:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100"
                  @click.stop
                />
              </UDropdownMenu>
            </div>
          </li>
        </ul>
      </section>
    </div>

    <div class="flex items-center justify-between border-t border-default pt-3">
      <UButton
        color="neutral"
        variant="ghost"
        icon="i-lucide-settings"
        label="Settings"
        size="sm"
        @click="emit('open-settings')"
      />
      <UColorModeButton size="sm" />
    </div>

    <UModal
      v-model:open="deleteOpen"
      title="Delete chat?"
      :description="`“${deleteTarget?.title ?? ''}” and its messages will be permanently deleted.`"
      :ui="{ footer: 'justify-end' }"
    >
      <template #footer>
        <UButton color="neutral" variant="outline" @click="deleteOpen = false">
          Cancel
        </UButton>
        <UButton color="error" @click="confirmDelete">Delete</UButton>
      </template>
    </UModal>
  </div>
</template>
