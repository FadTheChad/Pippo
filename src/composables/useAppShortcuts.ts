import { useActiveElement } from "@vueuse/core";
import { computed } from "vue";
import { useConnectWizard } from "./useConnectWizard";
import { useConversationMenu } from "./useConversationMenu";
import { useConversations } from "./useConversations";
import { useLibrary } from "./useLibrary";
import { useSettings } from "./useSettings";
import { useShell } from "./useShell";
import { useTabs } from "./useTabs";

export function useAppShortcuts() {
  const { create } = useConversations();
  const { activeTabId, closeTab, cycle, jump, openLibrary, pendingClose } =
    useTabs();
  const { openSettings, settingsOpen } = useSettings();
  const { paletteOpen, openPalette, sidebarOpen, toggleSidebar } = useShell();
  const { open: wizardOpen } = useConnectWizard();
  const { deleteOpen } = useConversationMenu();
  const { renameOpen, deleteOpen: bookDeleteOpen } = useLibrary();
  const focus = useActiveElement();
  const modalActive = computed(
    () =>
      !!focus.value?.closest(
        '[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"],[aria-expanded="true"][role="combobox"]',
      ) ||
      !!pendingClose.value ||
      settingsOpen.value ||
      wizardOpen.value ||
      deleteOpen.value ||
      renameOpen.value ||
      bookDeleteOpen.value,
  );
  // Leave formatting and link shortcuts to the note editor.
  const inEditor = computed(
    () =>
      !!focus.value?.closest(
        '[contenteditable="true"],[contenteditable="plaintext-only"]',
      ),
  );
  // Ignore IME keystrokes and held commands (especially Close tab). Cycling
  // through tabs is the one operation where key repeat is useful.
  function shortcut(run: () => void, repeat = false) {
    return {
      usingInput: true,
      handler(event?: KeyboardEvent) {
        if (
          event?.isComposing ||
          event?.keyCode === 229 ||
          (event?.repeat && !repeat)
        )
          return;
        run();
      },
    };
  }
  const jumps = Object.fromEntries(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
      `meta_${n}`,
      shortcut(() => jump(n)),
    ]),
  );
  const global = {
    meta_n: shortcut(() => create()),
    meta_t: shortcut(() => create({ newTab: true })),
    meta_shift_n: shortcut(() => openLibrary({ newTab: true })),
    meta_w: shortcut(() => closeTab(activeTabId.value)),
    ctrl_tab: shortcut(() => cycle(1), true),
    ctrl_shift_tab: shortcut(() => cycle(-1), true),
    ...jumps,
    "meta_,": shortcut(openSettings),
  };
  const palette = {
    meta_k: shortcut(() => {
      if (paletteOpen.value) paletteOpen.value = false;
      else openPalette();
    }),
  };
  const navigation = { ...palette, meta_b: shortcut(toggleSidebar) };
  const all = { ...global, ...navigation };
  defineShortcuts(
    computed(() => {
      if (paletteOpen.value) return palette;
      // The compact sidebar is a non-portaled slideover. Let its own shortcut
      // close it and let workspace search replace it, but not a nested dialog.
      if (
        sidebarOpen.value &&
        focus.value?.closest('#app [role="dialog"]') &&
        !deleteOpen.value
      )
        return navigation;
      if (modalActive.value) return {};
      return inEditor.value ? global : all;
    }),
  );
}
