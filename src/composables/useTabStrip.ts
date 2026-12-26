import { useEventListener, useResizeObserver, useScroll } from "@vueuse/core";
import {
  computed,
  nextTick,
  onMounted,
  onScopeDispose,
  type Ref,
  ref,
  watch,
} from "vue";
import { type Tab, useTabs } from "./useTabs";

type Scroller = Readonly<Ref<HTMLElement | null>>;

export function useTabStrip(
  scroller: Scroller,
  closable: (tab: Tab) => boolean,
) {
  const { tabs, activeTabId, activate, closeTab, move } = useTabs();
  const els = new Map<string, HTMLElement>();
  function setEl(id: string, el: unknown) {
    if (el instanceof HTMLElement) els.set(id, el);
    else els.delete(id);
  }

  // Tabs shrink to their minimum width, then the strip scrolls.
  const { arrivedState, measure } = useScroll(scroller);
  const overflow = computed(
    () => tabs.value.length > 1 && (!arrivedState.left || !arrivedState.right),
  );
  const fade = computed(() => {
    if (!overflow.value) return;
    const l = arrivedState.left ? "currentColor" : "transparent";
    const r = arrivedState.right ? "currentColor" : "transparent";
    const mask = `linear-gradient(to right, ${l}, currentColor 1rem, currentColor calc(100% - 1rem), ${r})`;
    return { maskImage: mask, WebkitMaskImage: mask };
  });
  function reveal(id: string) {
    els.get(id)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function refresh() {
    measure();
    reveal(focusId.value ?? activeTabId.value);
  }
  onMounted(refresh);
  useResizeObserver(scroller, refresh);

  function onWheel(event: WheelEvent) {
    const el = scroller.value;
    if (!el || Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;
    el.scrollLeft += event.deltaY;
  }

  watch(activeTabId, (id) => reveal(id), { flush: "post" });

  // Roving focus: Tab lands on the focused (else active) tab, arrows move.
  const focusId = ref<string | null>(null);
  const tabIndex = (tab: Tab) =>
    (focusId.value ?? activeTabId.value) === tab.id ? 0 : -1;

  function focusTab(id: string) {
    els.get(id)?.focus({ preventScroll: true });
    reveal(id);
  }

  function focusAt(i: number) {
    const n = tabs.value.length;
    const tab = tabs.value[(i + n) % n];
    if (tab) focusTab(tab.id);
  }

  // Wait for an actual removal: shortcuts and confirmation dialogs can also
  // close a tab, and a cancelled close must not move keyboard focus.
  watch(tabs, (next, previous) => {
    const focused = focusId.value;
    if (!focused || next.some((tab) => tab.id === focused)) return;
    const index = previous.findIndex((tab) => tab.id === focused);
    focusId.value = null;
    void nextTick(() => focusAt(Math.min(index, next.length - 1)));
  });

  function onKeydown(e: KeyboardEvent, i: number) {
    if (e.target !== e.currentTarget || e.isComposing) return;
    const tab = tabs.value[i];
    if (e.altKey && ["ArrowLeft", "ArrowRight"].includes(e.key)) {
      move(i, i + (e.key === "ArrowRight" ? 1 : -1));
      void nextTick(() => focusTab(tab.id));
    } else if (e.key === "ArrowRight") focusAt(i + 1);
    else if (e.key === "ArrowLeft") focusAt(i - 1);
    else if (e.key === "Home") focusAt(0);
    else if (e.key === "End") focusAt(tabs.value.length - 1);
    else if (e.key === "Enter" || e.key === " ") void activate(tab.id);
    else if (e.key === "Delete" && closable(tab)) void closeTab(tab.id);
    else return;
    e.preventDefault();
  }

  function onFocusOut(e: FocusEvent) {
    const root = e.currentTarget as HTMLElement;
    if (!root.contains(e.relatedTarget as Node | null)) focusId.value = null;
  }

  return {
    setEl,
    fade,
    overflow,
    refresh,
    focusTab,
    onWheel,
    focusId,
    tabIndex,
    onKeydown,
    onFocusOut,
    ...useTabDrag(scroller, els),
  };
}

// Tauri's native file-drop handler swallows HTML drag and drop on Windows.
// Use window listeners: moving a dragged node drops its pointer capture.
function useTabDrag(scroller: Scroller, els: ReadonlyMap<string, HTMLElement>) {
  const { tabs, activate, move } = useTabs();
  const dragging = ref<string | null>(null);
  const displacement = ref(0);
  let drag: {
    id: string;
    pointerId: number;
    start: number;
    offset: number;
  } | null = null;
  let pointer = 0;
  let frame = 0;

  function onPointerDown(e: PointerEvent, tab: Tab) {
    if (e.button !== 0 || drag) return;
    void activate(tab.id);
    if (tabs.value.length < 2) return;
    pointer = e.clientX;
    drag = {
      id: tab.id,
      pointerId: e.pointerId,
      start: pointer,
      offset:
        pointer - (e.currentTarget as HTMLElement).getBoundingClientRect().left,
    };
  }

  function track() {
    frame = 0;
    const strip = scroller.value;
    if (!drag || !strip) return;
    const { id, offset } = drag;
    const from = tabs.value.findIndex((tab) => tab.id === id);
    if (from === -1) return endDrag();
    const bounds = strip.getBoundingClientRect();
    const before = strip.scrollLeft;
    if (pointer < bounds.left + 22) strip.scrollLeft -= 8;
    else if (pointer > bounds.right - 22) strip.scrollLeft += 8;
    dragging.value = id;
    let to = from;
    tabs.value.forEach((tab, i) => {
      const el = els.get(tab.id);
      if (i === from || !el) return;
      const rect = el.getBoundingClientRect();
      const mid = rect.left + rect.width / 2;
      if (i > from && pointer > mid) to = Math.max(to, i);
      if (i < from && pointer < mid) to = Math.min(to, i);
    });
    if (to !== from) move(from, to);
    const slot = els.get(id)?.closest(".tab-slot");
    if (slot)
      displacement.value =
        pointer - offset - slot.getBoundingClientRect().left - 2;
    if (to !== from || before !== strip.scrollLeft)
      frame = requestAnimationFrame(track);
  }
  useEventListener(window, "pointermove", (event) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    pointer = event.clientX;
    if (frame || (Math.abs(pointer - drag.start) < 4 && !dragging.value))
      return;
    frame = requestAnimationFrame(track);
  });

  function endDrag() {
    drag = null;
    dragging.value = null;
    cancelAnimationFrame(frame);
    frame = 0;
    displacement.value = 0;
  }
  onScopeDispose(endDrag);
  useEventListener(
    window,
    ["pointerup", "pointercancel"],
    (event: PointerEvent) => {
      if (drag?.pointerId === event.pointerId) endDrag();
    },
  );
  useEventListener(window, "blur", endDrag);
  return { dragging, displacement, onPointerDown };
}
