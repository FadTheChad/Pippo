<script setup lang="ts">
import type { ContextMenuItem, DropdownMenuItem } from "@nuxt/ui";
import { useEventListener, useResizeObserver, useScroll } from "@vueuse/core";
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversationMenu } from "../composables/useConversationMenu";
import { useConversations } from "../composables/useConversations";
import { useLibrary } from "../composables/useLibrary";
import { useTabs } from "../composables/useTabs";
import { useNewTabKinds } from "../lib/tabKinds";
import { DASHBOARD_ID, type Tab } from "../lib/tabs";
import AppLogo from "./AppLogo.vue";

const {
  tabs,
  activeTabId,
  activate,
  closeTab,
  closeOthers,
  closeToRight,
  move,
} = useTabs();
const { conversations } = useConversations();
const { books, askDelete, askRename } = useLibrary();
const { items: chatItems, renameRequest } = useConversationMenu();
const { isStreaming } = useChatSessions();
const kinds = useNewTabKinds();

const byId = computed(() => new Map(conversations.value.map((c) => [c.id, c])));
const booksById = computed(() => new Map(books.value.map((b) => [b.id, b])));
const pageTabs = computed(() => tabs.value.slice(1));
const kindItems = computed<DropdownMenuItem[][]>(() => [
  kinds.value.map((kind) => ({
    label: kind.label,
    icon: kind.icon,
    kbds: kind.kbds,
    onSelect: () => {
      void kind.open();
    },
  })),
]);

function title(tab: Tab) {
  if (tab.kind === "dashboard") return "Dashboard";
  if (tab.kind === "draft") return "New chat";
  if (tab.kind === "library") return "Library";
  if (tab.kind === "book") {
    return booksById.value.get(tab.bookId)?.title || "Book";
  }
  return byId.value.get(tab.conversationId)?.title || "Untitled";
}

// Rename opens the page's inline editor, which must keep the focus the
// closing menu would hand back to the tab.
let keepFocus = false;
function onCloseAutoFocus(e: Event) {
  if (keepFocus) e.preventDefault();
  keepFocus = false;
}

function menu(tab: Tab, i: number): ContextMenuItem[][] {
  if (tab.kind === "dashboard") {
    return [
      [
        {
          label: "Close all tabs",
          icon: "i-lucide-x",
          onSelect: () => closeOthers(DASHBOARD_ID),
        },
      ],
    ];
  }
  const close: ContextMenuItem[] = [
    {
      label: "Close tab",
      icon: "i-lucide-x",
      kbds: ["meta", "w"],
      onSelect: () => closeTab(tab.id),
    },
    {
      label: "Close other tabs",
      icon: "i-lucide-copy-x",
      disabled: tabs.value.length < 3,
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

const els = new Map<string, HTMLElement>();
function setEl(id: string, el: unknown) {
  if (el instanceof HTMLElement) els.set(id, el);
  else els.delete(id);
}

// Overflow: tabs shrink to their minimum width, then the strip scrolls.
const scroller = useTemplateRef<HTMLElement>("scroller");
const { arrivedState, measure } = useScroll(scroller);
const fade = computed(() => {
  const l = arrivedState.left ? "#000" : "transparent";
  const r = arrivedState.right ? "#000" : "transparent";
  const mask = `linear-gradient(to right, ${l}, #000 1.5rem, #000 calc(100% - 1.5rem), ${r})`;
  return { maskImage: mask, WebkitMaskImage: mask };
});

onMounted(measure);
useResizeObserver(scroller, () => measure());

function onWheel(e: WheelEvent) {
  const el = scroller.value;
  if (!el || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  el.scrollLeft += e.deltaY;
}

watch(
  [activeTabId, () => tabs.value.length],
  async () => {
    await nextTick();
    measure();
    els
      .get(activeTabId.value)
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  },
  { flush: "post" },
);

// Roving focus: Tab lands on the focused (else active) tab, arrows move.
const focusId = ref<string | null>(null);
const tabIndex = (tab: Tab) =>
  (focusId.value ?? activeTabId.value) === tab.id ? 0 : -1;

function focusAt(i: number) {
  const n = tabs.value.length;
  const tab = tabs.value[(i + n) % n];
  els.get(tab.id)?.focus();
}

function onKeydown(e: KeyboardEvent, i: number) {
  const tab = tabs.value[i];
  if (e.key === "ArrowRight") focusAt(i + 1);
  else if (e.key === "ArrowLeft") focusAt(i - 1);
  else if (e.key === "Home") focusAt(0);
  else if (e.key === "End") focusAt(tabs.value.length - 1);
  else if (e.key === "Enter" || e.key === " ") void activate(tab.id);
  else if (e.key === "Delete" && tab.kind !== "dashboard") {
    void closeTab(tab.id);
    // closeTab updates the list synchronously; focus what took its place.
    focusAt(Math.min(i, tabs.value.length - 1));
  } else return;
  e.preventDefault();
}

function onFocusOut(e: FocusEvent) {
  const root = e.currentTarget as HTMLElement;
  if (!root.contains(e.relatedTarget as Node | null)) focusId.value = null;
}

// Drag reorder with pointer events: Tauri's native file-drop handler
// swallows HTML drag and drop on Windows.
const dragging = ref<string | null>(null);
let drag: { id: string; x: number } | null = null;

function onPointerDown(e: PointerEvent, tab: Tab) {
  if (e.button !== 0) return;
  void activate(tab.id);
  if (tab.kind !== "dashboard") drag = { id: tab.id, x: e.clientX };
}

// Window listeners rather than pointer capture: reordering moves the
// dragged node, which drops its capture.
useEventListener(window, "pointermove", (e: PointerEvent) => {
  if (!drag) return;
  if (!dragging.value && Math.abs(e.clientX - drag.x) < 4) return;
  dragging.value = drag.id;
  const from = tabs.value.findIndex((t) => t.id === drag?.id);
  let to = from;
  tabs.value.forEach((t, i) => {
    const el = els.get(t.id);
    if (i === 0 || i === from || !el) return;
    const r = el.getBoundingClientRect();
    const mid = r.left + r.width / 2;
    if (i > from && e.clientX > mid) to = Math.max(to, i);
    if (i < from && e.clientX < mid) to = Math.min(to, i);
  });
  if (to !== from) move(from, to);
});

function endDrag() {
  drag = null;
  dragging.value = null;
}
useEventListener(window, "pointerup", endDrag);
useEventListener(window, "pointercancel", endDrag);
useEventListener(window, "blur", endDrag);

function onAuxClick(e: MouseEvent, tab: Tab) {
  if (e.button === 1 && tab.kind !== "dashboard") void closeTab(tab.id);
}
</script>

<template>
  <div data-tauri-drag-region class="flex h-full min-w-0 items-center gap-1">
    <div
      role="tablist"
      aria-label="Open tabs"
      data-tauri-drag-region
      class="flex h-full min-w-0 items-center"
      @focusout="onFocusOut"
    >
      <UContextMenu
        :items="menu(tabs[0], 0)"
        :disabled="tabs.length < 2"
        :content="{ onCloseAutoFocus }"
      >
        <UTooltip text="Dashboard" :content="{ side: 'bottom' }">
          <div
            :ref="(el) => setEl(tabs[0].id, el)"
            role="tab"
            aria-label="Dashboard"
            :aria-selected="activeTabId === tabs[0].id"
            :tabindex="tabIndex(tabs[0])"
            class="tab flex size-7 shrink-0 items-center justify-center"
            @pointerdown="onPointerDown($event, tabs[0])"
            @click="activate(tabs[0].id)"
            @focus="focusId = tabs[0].id"
            @keydown="onKeydown($event, 0)"
          >
            <AppLogo size="sm" />
          </div>
        </UTooltip>
      </UContextMenu>

      <div
        ref="scroller"
        data-tauri-drag-region
        class="no-scrollbar flex h-full min-w-0 items-center overflow-x-auto px-1"
        :style="fade"
        @wheel.passive="onWheel"
      >
        <UContextMenu
          v-for="(tab, i) in pageTabs"
          :key="tab.id"
          :items="menu(tab, i + 1)"
          :content="{ onCloseAutoFocus }"
        >
          <div
            :ref="(el) => setEl(tab.id, el)"
            role="tab"
            :aria-selected="activeTabId === tab.id"
            :tabindex="tabIndex(tab)"
            :title="title(tab)"
            class="tab group flex h-7 w-44 min-w-20 shrink items-center gap-1.5 pr-1 pl-2.5 text-xs"
            :class="{ dragging: dragging === tab.id }"
            @pointerdown="onPointerDown($event, tab)"
            @click="activate(tab.id)"
            @auxclick="onAuxClick($event, tab)"
            @mousedown.middle.prevent
            @focus="focusId = tab.id"
            @keydown="onKeydown($event, i + 1)"
          >
            <span
              v-if="tab.kind === 'chat' && isStreaming(tab.conversationId)"
              class="pippo-pulse size-1.5 shrink-0 rounded-full bg-primary"
              role="status"
              aria-label="Replying"
            />
            <span class="min-w-0 flex-1 truncate">{{ title(tab) }}</span>
            <button
              type="button"
              tabindex="-1"
              aria-label="Close tab"
              class="close flex size-5 shrink-0 items-center justify-center rounded-sm text-muted hover:bg-accented hover:text-highlighted"
              @pointerdown.stop
              @click.stop="closeTab(tab.id)"
            >
              <UIcon name="i-lucide-x" class="size-3.5" />
            </button>
          </div>
        </UContextMenu>
      </div>
    </div>

    <UTooltip v-if="kinds[0]" text="New tab" :kbds="kinds[0].kbds">
      <UButton
        color="neutral"
        variant="ghost"
        size="xs"
        icon="i-lucide-plus"
        aria-label="New tab"
        square
        class="shrink-0 text-muted"
        @click="kinds[0].open()"
      />
    </UTooltip>
    <UDropdownMenu :items="kindItems" :content="{ align: 'start' }">
      <UButton
        color="neutral"
        variant="ghost"
        size="xs"
        icon="i-lucide-chevron-down"
        aria-label="Choose new tab kind"
        square
        class="shrink-0 text-muted"
      />
    </UDropdownMenu>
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
  border-radius: var(--radius-md);
  color: var(--ui-text-muted);
  transition:
    background-color 0.12s,
    color 0.12s;
}
.tab:hover {
  background: color-mix(in srgb, var(--ui-bg-elevated) 70%, transparent);
  color: var(--ui-text-highlighted);
}
.tab[aria-selected="true"] {
  background: var(--ui-bg);
  color: var(--ui-text-highlighted);
  box-shadow:
    0 0 0 1px var(--ui-border),
    0 1px 2px color-mix(in srgb, var(--ui-text) 8%, transparent);
}
.tab.dragging {
  z-index: 1;
  box-shadow:
    0 0 0 1px var(--ui-border-accented),
    0 4px 10px color-mix(in srgb, var(--ui-text) 14%, transparent);
}

/* Hairline dividers between resting tabs, as in native tab strips. */
.tab + .tab::before {
  content: "";
  position: absolute;
  left: -1px;
  top: 25%;
  height: 50%;
  width: 1px;
  background: var(--ui-border);
}
.tab:hover::before,
.tab:hover + .tab::before,
.tab[aria-selected="true"]::before,
.tab[aria-selected="true"] + .tab::before {
  opacity: 0;
}

/* Close shows on the active tab and on hover, keeping its space. */
.close {
  opacity: 0;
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
</style>
