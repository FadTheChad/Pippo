import { useMediaQuery } from "@vueuse/core";
import { nextTick, onScopeDispose, ref, watch } from "vue";

const paletteOpen = ref(false);
const sidebarOpen = ref(false);
const sidebarCollapsed = ref(false);
const isDesktop = useMediaQuery("(min-width: 1024px)");

// Escape cancels the active composition before it can dismiss a dialog.
export function preventImeDismiss(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) event.preventDefault();
}

// Programmatic dialogs don't have a Reka trigger. Keep the original launcher
// across a handoff (e.g. workspace search → Settings), not the closing menu.
export function useDialogFocus(
  isOpen: () => boolean,
  returnTo?: () => HTMLElement | null,
) {
  let launcher: HTMLElement | null = null;
  let disposed = false;
  onScopeDispose(() => {
    disposed = true;
  });
  watch(
    isOpen,
    (open) => {
      if (!open) return;
      const active = document.activeElement;
      const trigger = active
        ?.closest('[role="menu"]')
        ?.getAttribute("aria-labelledby");
      launcher = trigger
        ? document.getElementById(trigger)
        : active instanceof HTMLElement
          ? active
          : null;
      if (launcher?.closest('#app [role="dialog"]') && !sidebarOpen.value) {
        launcher = document.querySelector<HTMLElement>(
          '[role="tabpanel"][id^="panel-"]:not([hidden], [inert]) button[data-slot="toggle"]',
        );
      }
    },
    { immediate: true },
  );
  return async (event: Event) => {
    event.preventDefault();
    await nextTick();
    if (!disposed && isOpen()) return;
    const target = launcher;
    launcher = null;
    // Navigation or a new dialog may already have put focus somewhere useful.
    const active = document.activeElement;
    if (
      active &&
      active !== document.body &&
      !active.closest(
        '[data-state="closed"][role="dialog"], .tab-leave-active, [inert]',
      )
    )
      return;
    for (const candidate of [returnTo?.(), target]) {
      if (
        !candidate?.isConnected ||
        candidate === document.body ||
        candidate.closest(
          '[inert], [hidden], .tab-leave-active, [role="dialog"][data-state="closed"]',
        )
      )
        continue;
      candidate.focus({ preventScroll: true });
      if (document.activeElement === candidate) return;
    }
    const panel = document.querySelector(
      '[role="tabpanel"][id^="panel-"]:not([hidden], [inert])',
    );
    const fallback =
      panel?.querySelector<HTMLElement>(".prompt-surface textarea:enabled") ??
      document.querySelector<HTMLElement>(
        '[role="tab"][aria-selected="true"][id^="tab-"]',
      );
    fallback?.focus({ preventScroll: true });
  };
}

function openPalette() {
  sidebarOpen.value = false;
  paletteOpen.value = true;
}

function toggleSidebar() {
  if (isDesktop.value) sidebarCollapsed.value = !sidebarCollapsed.value;
  else sidebarOpen.value = !sidebarOpen.value;
}

export function useShell() {
  return {
    paletteOpen,
    openPalette,
    sidebarOpen,
    sidebarCollapsed,
    isDesktop,
    toggleSidebar,
  };
}
