<script setup lang="ts">
import type { ContextMenuItem } from "@nuxt/ui";
import { computed, ref, useTemplateRef } from "vue";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversationMenu } from "../composables/useConversationMenu";
import { useConversations } from "../composables/useConversations";
import { useLibrary } from "../composables/useLibrary";
import { hasPendingReview } from "../composables/useProject";
import { useTabStrip } from "../composables/useTabStrip";
import { useTabs } from "../composables/useTabs";
import type { Tab } from "../lib/tabs";

const {
  tabs,
  activeTabId,
  activate,
  closeTab,
  closeOthers,
  closeToRight,
  pendingClose,
  move,
} = useTabs();
const { conversations, create } = useConversations();
const { books, askDelete, askRename } = useLibrary();
const { items: chatItems, renameRequest } = useConversationMenu();
const { isStreaming } = useChatSessions();

const byId = computed(() => new Map(conversations.value.map((c) => [c.id, c])));
const booksById = computed(() => new Map(books.value.map((b) => [b.id, b])));

function title(tab: Tab) {
  if (tab.kind === "draft") return "New chat";
  if (tab.kind === "library") return "Library";
  if (tab.kind === "book") {
    return booksById.value.get(tab.bookId)?.title || "Book";
  }
  return byId.value.get(tab.conversationId)?.title || "Untitled";
}

// A lone empty chat is already what closing would leave.
const closable = (tab: Tab) => tabs.value.length > 1 || tab.kind !== "draft";

// Rename opens the page's inline editor, which must keep the focus the
// closing menu would hand back to the tab.
let keepFocus = false;
let closingTab = false;
function onCloseAutoFocus(e: Event) {
  if (keepFocus || closingTab) e.preventDefault();
  if (closingTab) {
    if (!pendingClose.value) focusTab(activeTabId.value);
    closingTab = false;
  }
  keepFocus = false;
}

function menu(tab: Tab, i: number): ContextMenuItem[][] {
  const close: ContextMenuItem[] = [
    {
      label: "Move tab left",
      disabled: i === 0,
      onSelect: () => move(i, i - 1),
    },
    {
      label: "Move tab right",
      disabled: i === tabs.value.length - 1,
      onSelect: () => move(i, i + 1),
    },
    {
      label: "Close tab",
      icon: "i-lucide-x",
      kbds: ["meta", "w"],
      disabled: !closable(tab),
      onSelect: () => {
        closingTab = true;
        void closeTab(tab.id);
      },
    },
    {
      label: "Close other tabs",
      icon: "i-lucide-copy-x",
      disabled: tabs.value.length < 2,
      onSelect: () => closeOthers(tab.id),
    },
    {
      label: "Close tabs to the right",
      icon: "i-lucide-arrow-right-to-line",
      disabled: i === tabs.value.length - 1,
      onSelect: () => closeToRight(tab.id),
    },
  ];
  const book = tab.kind === "book" && booksById.value.get(tab.bookId);
  if (tab.kind === "book") {
    return [
      close,
      [
        {
          label: "Rename",
          icon: "i-lucide-pencil",
          disabled: !book,
          onSelect: () => {
            if (!book) return;
            keepFocus = true;
            askRename(book);
          },
        },
      ],
      [
        {
          label: "Delete book",
          icon: "i-lucide-trash-2",
          color: "error",
          disabled: !book,
          onSelect: () => {
            if (!book) return;
            keepFocus = true;
            askDelete(book);
          },
        },
      ],
    ];
  }
  const c = tab.kind === "chat" && byId.value.get(tab.conversationId);
  if (!c) return [close];
  return [
    close,
    ...chatItems(c, async () => {
      keepFocus = true;
      await activate(tab.id);
      renameRequest.value = c.id;
    }),
  ];
}

const scroller = useTemplateRef<HTMLElement>("scroller");
const {
  setEl,
  fade,
  overflow,
  refresh,
  focusTab,
  onWheel,
  focusId,
  tabIndex,
  onFocusOut,
  onKeydown,
  dragging,
  displacement,
  onPointerDown,
} = useTabStrip(scroller, closable);

function awaitingReview(tab: Tab) {
  return tab.kind === "chat" && hasPendingReview(tab.conversationId);
}

function tabLabel(tab: Tab) {
  if (awaitingReview(tab)) return `${title(tab)} · Awaiting review`;
  if (tab.kind === "chat" && isStreaming(tab.conversationId))
    return `${title(tab)} · Replying`;
  return title(tab);
}

const tooltip = ref<string>();
function showTooltip(id: string, open: boolean) {
  if (!open) {
    if (tooltip.value === id) tooltip.value = undefined;
    return;
  }
  const label = document
    .getElementById(`tab-${id}`)
    ?.querySelector("[data-tab-label]");
  if (label && label.scrollWidth > label.clientWidth) tooltip.value = id;
}

function closeFromStrip(tab: Tab) {
  if (!closable(tab)) return;
  focusTab(tab.id);
  void closeTab(tab.id);
}

let listedTab: string | undefined;
function onListClose(event: Event) {
  if (!listedTab) return;
  event.preventDefault();
  focusTab(listedTab);
  listedTab = undefined;
}

const tabList = computed(() =>
  tabs.value.map((tab) => ({
    label: tabLabel(tab),
    active: activeTabId.value === tab.id,
    icon:
      activeTabId.value === tab.id
        ? "i-lucide-check"
        : tab.kind === "book" || tab.kind === "library"
          ? "i-lucide-book-open"
          : "i-lucide-message-square",
    onSelect: () => {
      listedTab = tab.id;
      void activate(tab.id);
    },
  })),
);
</script>

<template>
  <div data-tauri-drag-region class="flex h-full min-w-0 items-center gap-0.5">
    <div
      ref="scroller"
      role="tablist"
      aria-label="Open tabs"
      data-tauri-drag-region
      class="no-scrollbar flex h-full min-w-0 scroll-px-4 items-center overflow-x-auto px-0.5"
      :style="fade"
      @focusout="onFocusOut"
      @wheel.passive="onWheel"
    >
      <TransitionGroup
        name="tab"
        @before-leave="el => el.setAttribute('inert', '')"
        @after-enter="refresh"
        @after-leave="refresh"
      >
        <div
          v-for="(tab, i) in tabs"
          :key="tab.id"
          class="tab-slot flex h-8 w-48 min-w-28 shrink px-0.5"
          :class="{'z-10':dragging===tab.id}"
        >
          <UContextMenu :items="menu(tab, i)" :content="{ onCloseAutoFocus }">
            <UTooltip
              :text="tabLabel(tab)"
              :open="tooltip === tab.id"
              :ui="{ content: 'h-auto max-w-sm', text: 'whitespace-normal wrap-anywhere' }"
              @update:open="showTooltip(tab.id, $event)"
            >
              <div
                :ref="(el) => setEl(tab.id, el)"
                role="tab"
                :id="`tab-${tab.id}`"
                :aria-controls="`panel-${tab.id}`"
                aria-haspopup="menu"
                :aria-label="tabLabel(tab)"
                :style="dragging===tab.id?{translate:`${displacement}px 0`}:undefined"
                :aria-selected="activeTabId === tab.id"
                :tabindex="tabIndex(tab)"
                class="tab flex h-full w-full min-w-0 items-center gap-1.5 pr-0.5 pl-2.5 text-xs"
                :class="{ dragging: dragging === tab.id }"
                @pointerdown="onPointerDown($event, tab)"
                @click="activate(tab.id)"
                @auxclick.middle.prevent="closeFromStrip(tab)"
                @mousedown.middle.prevent
                @focus="focusId = tab.id"
                @keydown="onKeydown($event, i)"
              >
                <UIcon
                  v-if="awaitingReview(tab)"
                  name="i-lucide-file-clock"
                  class="size-3.5 shrink-0 text-warning"
                  aria-hidden="true"
                />
                <span
                  v-else-if="tab.kind === 'chat' && isStreaming(tab.conversationId)"
                  class="pippo-pulse size-1.5 shrink-0 rounded-full bg-primary"
                  aria-hidden="true"
                />
                <UIcon
                  v-else-if="tab.kind === 'library' || tab.kind === 'book'"
                  name="i-lucide-book-open"
                  class="size-3.5 shrink-0 opacity-70"
                />
                <span data-tab-label class="truncate-label flex-1">{{
                  title(tab)
                }}</span>
                <button
                  v-if="closable(tab)"
                  type="button"
                  tabindex="-1"
                  aria-label="Close tab"
                  title="Close tab"
                  class="close compact-action flex shrink-0 rounded-md text-muted hover:bg-selected hover:text-highlighted"
                  @pointerdown.stop
                  @mousedown.prevent
                  @click.stop="closeFromStrip(tab)"
                >
                  <UIcon name="i-lucide-x" class="size-3.5" />
                </button>
              </div>
            </UTooltip>
          </UContextMenu>
        </div>
      </TransitionGroup>
    </div>

    <UDropdownMenu
      v-if="overflow"
      :items="tabList"
      :content="{ align: 'end', onCloseAutoFocus: onListClose }"
      :ui="{ content: 'w-72', itemLabel: 'whitespace-normal wrap-anywhere' }"
    >
      <UButton
        color="neutral"
        variant="ghost"
        icon="i-lucide-chevron-down"
        size="xs"
        aria-label="List open tabs"
        title="List open tabs"
        class="compact-action shrink-0 text-muted"
      />
    </UDropdownMenu>
    <UTooltip text="New chat" :kbds="['meta', 'T']">
      <UButton
        color="neutral"
        variant="ghost"
        size="xs"
        icon="i-lucide-plus"
        aria-label="New chat"
        square
        class="compact-action shrink-0 rounded-full text-muted"
        @click="create({ newTab: true })"
      />
    </UTooltip>
  </div>
</template>

<style scoped>
.no-scrollbar {
  scrollbar-width: none;
}
.no-scrollbar::-webkit-scrollbar {
  display: none;
}

.tab {
  position: relative;
  border-radius: var(--radius-lg);
  color: var(--ui-text-muted);
  transition:
    background-color var(--motion-fast) var(--ease-soft),
    color var(--motion-fast) var(--ease-soft),
    box-shadow var(--motion-normal) var(--ease-soft);
}
.tab:hover {
  background: var(--ui-bg-hover);
  color: var(--ui-text-highlighted);
}
.tab[aria-selected="true"] {
  background: var(--ui-bg-selected);
  color: var(--ui-text-highlighted);
  font-weight: 600;
  box-shadow:
    0 1px 2px color-mix(in srgb, var(--ui-text) 7%, transparent),
    0 2px 8px -2px color-mix(in srgb, var(--ui-text) 9%, transparent);
}
.tab.dragging {
  z-index: 1;
  box-shadow: 0 6px 16px -4px
    color-mix(in srgb, var(--ui-text) 22%, transparent);
}

/* Close shows on the active tab and on hover, keeping its space. */
.close {
  opacity: 0;
  transition: opacity var(--motion-fast) var(--ease-soft);
}
.tab:hover .close,
.tab:focus-visible .close,
.tab[aria-selected="true"] .close {
  opacity: 1;
}
@media (hover: none) {
  .close {
    opacity: 1;
  }
}

/* Tabs grow in, shrink out and slide when reordered. */
.tab-enter-active {
  animation: tab-grow var(--motion-layout) var(--ease-soft);
}
.tab-leave-active {
  animation: tab-grow var(--motion-normal) var(--ease-soft) reverse;
  pointer-events: none;
}
.tab-move {
  transition: transform var(--motion-layout) var(--ease-soft);
}
@keyframes tab-grow {
  from {
    max-width: 0;
    min-width: 0;
    opacity: 0;
  }
  to {
    max-width: 12rem;
    opacity: 1;
  }
}
@media (prefers-reduced-motion: reduce) {
  .tab-enter-active,
  .tab-leave-active {
    animation: none;
  }
  .tab-move {
    transition: none;
  }
}
</style>
