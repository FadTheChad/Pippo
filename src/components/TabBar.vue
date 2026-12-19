<script setup lang="ts">
import type { ContextMenuItem } from "@nuxt/ui";
import { computed, useTemplateRef } from "vue";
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
function onCloseAutoFocus(e: Event) {
  if (keepFocus) e.preventDefault();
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
      onSelect: () => closeTab(tab.id),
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

function onAuxClick(e: MouseEvent, tab: Tab) {
  if (e.button === 1 && closable(tab)) void closeTab(tab.id);
}
</script>

<template>
  <div data-tauri-drag-region class="flex h-full min-w-0 items-center gap-0.5">
    <div
      ref="scroller"
      role="tablist"
      aria-label="Open tabs"
      data-tauri-drag-region
      class="no-scrollbar flex h-full min-w-0 items-center overflow-x-auto px-0.5"
      :style="fade"
      @focusout="onFocusOut"
      @wheel.passive="onWheel"
    >
      <TransitionGroup name="tab">
        <div
          v-for="(tab, i) in tabs"
          :key="tab.id"
          class="tab-slot flex h-7 w-48 min-w-24 shrink px-0.5"
          :class="{'z-10':dragging===tab.id}"
        >
          <UContextMenu :items="menu(tab, i)" :content="{ onCloseAutoFocus }">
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
              :title="tabLabel(tab)"
              class="tab flex h-full w-full min-w-0 items-center gap-2 pr-1 pl-3 text-xs"
              :class="{ dragging: dragging === tab.id }"
              @pointerdown="onPointerDown($event, tab)"
              @click="activate(tab.id)"
              @auxclick="onAuxClick($event, tab)"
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
              <span class="min-w-0 flex-1 truncate">{{ title(tab) }}</span>
              <button
                v-if="closable(tab)"
                type="button"
                tabindex="-1"
                aria-label="Close tab"
                class="close flex size-5 shrink-0 items-center justify-center rounded-full text-muted hover:bg-accented hover:text-highlighted"
                @pointerdown.stop
                @click.stop="closeTab(tab.id)"
              >
                <UIcon name="i-lucide-x" class="size-3" />
              </button>
            </div>
          </UContextMenu>
        </div>
      </TransitionGroup>
    </div>

    <UTooltip text="New chat" :kbds="['meta', 'T']">
      <UButton
        color="neutral"
        variant="ghost"
        size="xs"
        icon="i-lucide-plus"
        aria-label="New chat"
        square
        class="shrink-0 rounded-full text-muted"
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
  background: color-mix(in srgb, var(--ui-bg-elevated) 80%, transparent);
  color: var(--ui-text-highlighted);
}
.tab[aria-selected="true"] {
  background: var(--ui-bg);
  color: var(--ui-text-highlighted);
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
  transition: opacity 120ms var(--ease-soft);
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
