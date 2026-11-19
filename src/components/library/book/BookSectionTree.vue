<script setup lang="ts">
import type { TreeItem } from "@nuxt/ui";
import type { TreeItemSelectEvent } from "reka-ui";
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

const items = computed<BookTreeItem[]>(() =>
  props.sections
    .filter((section) => section.depth === 0)
    .map((section) => ({
      id: section.id,
      label: section.title,
      section,
      defaultExpanded: true,
      children: props.sections
        .filter((child) => child.parentId === section.id)
        .map((child) => ({
          id: child.id,
          label: child.title,
          section: child,
        })),
    })),
);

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

function onSelect(event: TreeItemSelectEvent<BookTreeItem>) {
  // The checkbox handles selection; the title and expander have other jobs.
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
        link: 'min-w-0 gap-1 px-1.5',
        linkLabel: 'min-w-0 flex-1',
      }"
      @select="onSelect"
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
        <button
          type="button"
          class="flex min-w-0 flex-1 items-baseline gap-2 rounded-sm px-1 py-0.5 text-left"
          :class="
            activeSectionId === item.id
              ? 'text-primary'
              : 'text-default hover:text-highlighted'
          "
          @click.stop="emit('read', item.id)"
        >
          <span class="min-w-0 flex-1 truncate">{{ item.section.title }}</span>
          <span class="shrink-0 text-[10px] font-normal text-dimmed">
            {{ pages(item.section) }}
          </span>
        </button>
      </template>
    </UTree>
  </section>
</template>
