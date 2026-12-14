<script setup lang="ts">
import type { TreeItem } from "@nuxt/ui";
import type { TreeItemSelectEvent, TreeItemToggleEvent } from "reka-ui";
import { computed } from "vue";
import type { SectionDto } from "../../../bindings";
import {
  effectiveSectionIds,
  type NoteSelection,
  selectionCount,
  toggleWholeBook,
} from "../../../lib/notes";

type BookTreeItem = TreeItem & {
  id: string;
  section: SectionDto;
  children?: BookTreeItem[];
};

const props = defineProps<{
  sections: SectionDto[];
  activeSectionId?: string | null;
}>();
const emit = defineEmits<{ read: [sectionId: string] }>();
const selection = defineModel<NoteSelection>("selection", { required: true });

const items = computed<BookTreeItem[]>(() => {
  const toItem = (section: SectionDto): BookTreeItem => ({
    id: section.id,
    label: section.title,
    section,
    class:
      section.id === props.activeSectionId
        ? "text-primary before:bg-primary/10 hover:text-primary hover:before:bg-primary/15"
        : undefined,
  });
  const roots: BookTreeItem[] = [];
  const nodes = new Map(props.sections.map((s) => [s.id, toItem(s)]));
  for (const node of nodes.values()) {
    const parent = node.section.parentId && nodes.get(node.section.parentId);
    if (parent) {
      parent.children ??= [];
      parent.children.push(node);
      parent.defaultExpanded = true;
    } else roots.push(node);
  }
  return roots;
});

const flatItems = computed(() =>
  items.value.flatMap((item) => [item, ...(item.children ?? [])]),
);

const treeValue = computed<BookTreeItem[]>({
  get: () => {
    const picked = new Set(
      effectiveSectionIds(props.sections, selection.value),
    );
    return flatItems.value.filter((item) => picked.has(item.id));
  },
  set: (next) => {
    if (selection.value.wholeBook) return;
    const sectionIds = next.map((item) => item.id);
    selection.value = {
      wholeBook: false,
      sectionIds: effectiveSectionIds(props.sections, {
        wholeBook: false,
        sectionIds,
      }),
    };
  },
});

const wholeBook = computed({
  get: () => selection.value.wholeBook,
  set: (checked: boolean) => {
    selection.value = toggleWholeBook(selection.value, checked);
  },
});

const count = computed(() => selectionCount(props.sections, selection.value));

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
    <div class="flex items-center justify-between gap-2 px-3 py-2">
      <UCheckbox v-model="wholeBook" label="Whole book" size="sm" />
      <span class="shrink-0 text-xs text-dimmed tabular-nums">
        {{
          selection.wholeBook ? `${sections.length} sections` : `${count} selected`
        }}
      </span>
    </div>

    <UTree
      v-model="treeValue"
      :items="items"
      :get-key="(item: BookTreeItem) => item.id"
      :as="{ link: 'div' }"
      multiple
      propagate-select
      bubble-select
      color="neutral"
      size="sm"
      class="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3"
      :ui="{
        listWithChildren: 'ms-3.5',
        itemWithChildren: 'ps-1',
        link: 'min-w-0 gap-2 px-1.5 text-default before:bg-transparent hover:text-highlighted hover:before:bg-elevated/70',
        linkLabel: 'flex min-w-0 flex-1 items-baseline gap-2',
      }"
      @select="onSelect"
      @toggle="onToggle"
    >
      <template #item-leading="{ item, selected, indeterminate, handleSelect }">
        <UCheckbox
          :model-value="
            selection.wholeBook
              ? true
              : indeterminate
                ? 'indeterminate'
                : selected
          "
          :disabled="selection.wholeBook"
          :aria-label="`Include ${item.section.title}`"
          tabindex="-1"
          size="sm"
          @change="handleSelect"
          @click.stop
        />
      </template>

      <template #item-label="{ item }">
        <span
          class="min-w-0 flex-1 truncate"
          :aria-current="activeSectionId === item.id ? 'true' : undefined"
        >
          {{ item.section.title }}
        </span>
        <span class="shrink-0 text-xs font-normal text-muted">
          {{ pages(item.section) }}
        </span>
      </template>

      <template #item-trailing="{ item, expanded, handleToggle }">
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
          class="-me-1 p-0.5"
          @click.stop="handleToggle"
        />
      </template>
    </UTree>
  </section>
</template>
