<script setup lang="ts">
import type { TreeItem } from "@nuxt/ui";
import type { TreeItemSelectEvent, TreeItemToggleEvent } from "reka-ui";
import { computed, nextTick, onMounted, ref, useTemplateRef } from "vue";
import type { SectionDto } from "../../../bindings";
import { useLibrary } from "../../../composables/useLibrary";
import { useStudyNavigation } from "../../../composables/useStudyNavigation";
import { readerState } from "../../../composables/useStudyState";
import {
  generationScope,
  type NoteSelection,
  selectionFromTree,
  toggleWholeBook,
} from "../../../lib/notes";
import { notify, notifyError } from "../../../lib/notify";

type BookTreeItem = TreeItem & {
  id: string;
  section: SectionDto;
  children?: BookTreeItem[];
};

const props = defineProps<{
  bookId: string;
  sections: SectionDto[];
  activeSectionId?: string | null;
}>();
const emit = defineEmits<{ read: [sectionId: string] }>();
const selection = defineModel<NoteSelection>("selection", { required: true });

const { ask } = useStudyNavigation();
const { books } = useLibrary();
const menuId = ref<string | null>(null);
const virtualize = computed(() =>
  props.sections.length > 100 ? { estimateSize: 32 } : false,
);

const outline = computed(() => {
  const roots: BookTreeItem[] = [];
  const nodes = new Map<string, BookTreeItem>();
  for (const section of props.sections) {
    nodes.set(section.id, { id: section.id, label: section.title, section });
  }
  for (const node of nodes.values()) {
    const parent = node.section.parentId && nodes.get(node.section.parentId);
    if (parent) {
      parent.children ??= [];
      parent.children.push(node);
    } else roots.push(node);
  }
  return { roots, nodes };
});

const workspace = readerState(props.bookId);
const tree = useTemplateRef<{ $el: HTMLElement }>("tree");
const expandedIds = computed({
  get: () =>
    workspace.expanded ??
    outline.value.roots
      .filter((item) => item.children?.length)
      .map((item) => item.id),
  set: (ids: string[]) => {
    workspace.expanded = ids;
  },
});
onMounted(async () => {
  await nextTick();
  if (tree.value && workspace.treeScroll)
    tree.value.$el.scrollTop = workspace.treeScroll;
});
function rememberScroll(event: Event) {
  workspace.treeScroll = (event.target as HTMLElement).scrollTop;
}
async function revealCurrent() {
  const id = props.activeSectionId;
  if (!id) return;
  const parent = outline.value.nodes.get(id)?.section.parentId;
  if (parent && !expandedIds.value.includes(parent))
    expandedIds.value = [...expandedIds.value, parent];
  await nextTick();
  const root = tree.value?.$el;
  if (!root) return;
  const current = root.querySelector<HTMLElement>('[aria-current="true"]');
  if (current) current.scrollIntoView({ block: "nearest" });
  else if (virtualize.value) {
    const expanded = new Set(expandedIds.value);
    let index = 0;
    for (const section of props.sections) {
      if (section.id === id) break;
      if (!section.parentId || expanded.has(section.parentId)) index++;
    }
    root.scrollTop = index * virtualize.value.estimateSize;
  }
}
const scope = computed(() => generationScope(props.sections, selection.value));
const treeValue = computed<BookTreeItem[]>({
  get: () => {
    const picked: BookTreeItem[] = [];
    for (const id of scope.value.included) {
      const node = outline.value.nodes.get(id);
      if (node) picked.push(node);
    }
    return picked;
  },
  set: (next) => {
    if (selection.value.wholeBook) return;
    selection.value = {
      wholeBook: false,
      sectionIds: selectionFromTree(
        props.sections,
        scope.value.included,
        new Set(next.map((item) => item.id)),
      ),
    };
  },
});

const wholeBook = computed({
  get: () => selection.value.wholeBook,
  set: (checked: boolean) => {
    selection.value = toggleWholeBook(selection.value, checked);
  },
});

async function copyReference(section: SectionDto) {
  const title = books.value.find((book) => book.id === props.bookId)?.title;
  const reference = [title, section.title, pages(section)]
    .filter(Boolean)
    .join(" · ");
  try {
    await navigator.clipboard.writeText(reference);
    notify({ title: "Reference copied" });
  } catch (error) {
    notifyError("Could not copy reference", error);
  }
}

function actions(section: SectionDto) {
  return [
    {
      label: "Open section",
      icon: "i-lucide-book-open",
      onSelect: () => emit("read", section.id),
    },
    {
      label: "Ask about section",
      icon: "i-lucide-message-square",
      onSelect: () =>
        ask(props.bookId, section.title, { kind: "section", id: section.id }),
    },
    {
      label: "Select for notes",
      icon: "i-lucide-list-checks",
      onSelect: () => {
        selection.value = { wholeBook: false, sectionIds: [section.id] };
      },
    },
    {
      label: "Copy reference",
      icon: "i-lucide-copy",
      onSelect: () => copyReference(section),
    },
  ];
}

function setMenu(id: string, open: boolean) {
  if (open) menuId.value = id;
  else if (menuId.value === id) menuId.value = null;
}

// A row click opens its section; the checkbox selects and the chevron expands.
function onSelect(event: TreeItemSelectEvent<BookTreeItem>) {
  const { originalEvent, value } = event.detail;
  if (
    originalEvent.type !== "click" &&
    !(
      originalEvent.type === "keydown" &&
      "key" in originalEvent &&
      originalEvent.key === "Enter"
    )
  )
    return;
  event.preventDefault();
  if (value) emit("read", value.id);
}

function onToggle(event: TreeItemToggleEvent<BookTreeItem>) {
  if (event.detail.originalEvent.type === "click") event.preventDefault();
}

function pages(section: SectionDto) {
  if (section.startPage == null || section.endPage == null) return "";
  return section.startPage === section.endPage
    ? `p. ${section.startPage}`
    : `pp. ${section.startPage}-${section.endPage}`;
}
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col" aria-label="Book sections">
    <div class="flex flex-wrap items-center justify-between gap-1 px-3 py-1.5">
      <UCheckbox
        v-model="wholeBook"
        label="Whole book"
        size="sm"
        color="neutral"
      />
      <UButton
        class="compact-action"
        aria-label="Show current section"
        title="Show current section"
        icon="i-lucide-map-pin"
        size="xs"
        variant="ghost"
        color="neutral"
        :disabled="!activeSectionId"
        @click="revealCurrent"
      />
      <span class="w-full text-xs text-muted tabular-nums" aria-live="polite"
        >For notes: {{ scope.summary }}</span
      >
    </div>

    <UTree
      v-model="treeValue"
      ref="tree"
      v-model:expanded="expandedIds"
      @scroll.passive="rememberScroll"
      :items="outline.roots"
      :virtualize="virtualize"
      :get-key="(item: BookTreeItem) => item.id"
      multiple
      color="neutral"
      size="sm"
      class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3"
      :ui="{
        listWithChildren: 'ms-3.5',
        itemWithChildren: 'ps-1',
      }"
      @select="onSelect"
      @toggle="onToggle"
    >
      <template
        #item-wrapper="{ item, level, selected, expanded, handleSelect, handleToggle, ui }"
      >
        <!-- Reka attaches the treeitem role and roving focus to this wrapper. -->
        <!-- biome-ignore lint/a11y/noStaticElementInteractions: The tree supplies the role and keyboard focus. -->
        <div
          :class="ui.link({class: 'min-w-0 p-0 before:bg-transparent hover:before:bg-transparent'})"
          :aria-current="activeSectionId === item.id ? 'true' : undefined"
          @keydown.shift.f10.stop.prevent="setMenu(item.id,true)"
          @keydown.context-menu.stop.prevent="setMenu(item.id,true)"
        >
          <UContextMenu
            :open="menuId === item.id"
            :items="actions(item.section)"
            @update:open="setMenu(item.id,$event)"
          >
            <div
              class="group flex h-8 w-full min-w-0 items-center gap-1 rounded-md px-1.5"
              :style="virtualize && level > 1 ? {paddingInlineStart: `${0.375 + (level - 1) * 1.125}rem`} : undefined"
              :class="activeSectionId === item.id ? 'bg-selected text-highlighted font-medium border-s-2 border-primary' : 'text-default hover:bg-hover'"
            >
              <UCheckbox
                :model-value="
            selection.wholeBook
              ? true
              : scope.mixed.has(item.id)
                ? 'indeterminate'
                : selected
          "
                :disabled="selection.wholeBook"
                :ui="{base: 'relative after:absolute after:-inset-1.5'}"
                color="neutral"
                :aria-label="`Include ${item.section.title}`"
                tabindex="-1"
                size="sm"
                @change="handleSelect"
                @click.stop
              />
              <span class="min-w-0 flex-1 truncate" :title="item.section.title">
                {{ item.section.title }}
              </span>
              <span
                class="relative flex shrink-0 items-center justify-end min-w-5"
              >
                <span
                  v-if="activeSectionId === item.id"
                  class="text-xs font-medium text-primary [@media(hover:hover)]:group-hover:invisible [@media(hover:hover)]:group-focus-within:invisible"
                  :title="pages(item.section)"
                  ><span class="sr-only">Current</span>
                  {{ item.section.startPage ?? 'Here' }}</span
                >
                <span
                  v-else
                  class="text-xs font-normal text-muted [@media(hover:hover)]:group-hover:invisible [@media(hover:hover)]:group-focus-within:invisible"
                  :title="pages(item.section)"
                  >{{
                    item.section.startPage
                  }}</span
                >
                <UButton
                  icon="i-lucide-ellipsis"
                  color="neutral"
                  variant="ghost"
                  size="xs"
                  tabindex="-1"
                  aria-haspopup="menu"
                  :aria-expanded="menuId === item.id"
                  :aria-label="`Section actions: ${item.section.title}`"
                  class="compact-action justify-center p-1 [@media(hover:hover)]:absolute [@media(hover:hover)]:opacity-0 [@media(hover:hover)]:group-hover:opacity-100 [@media(hover:hover)]:group-focus-within:opacity-100"
                  @click.stop="setMenu(item.id,true)"
                />
              </span>
              <UButton
                v-if="item.children?.length"
                icon="i-lucide-chevron-down"
                color="neutral"
                variant="ghost"
                size="xs"
                tabindex="-1"
                :aria-label="`${expanded ? 'Collapse' : 'Expand'} ${item.section.title}`"
                :ui="{
            leadingIcon: [
              'size-3.5 transition-transform duration-200 motion-reduce:transition-none',
              expanded && 'rotate-180',
            ],
          }"
                class="compact-action -me-1 justify-center p-1"
                @click.stop="handleToggle"
              />
            </div>
          </UContextMenu>
        </div>
      </template>
    </UTree>
  </section>
</template>
