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
  const { activeTabId, closeTab, cycle, jump, openLibrary } = useTabs();
  const { openSettings, settingsOpen } = useSettings();
  const { paletteOpen, openPalette, toggleSidebar } = useShell();
  const { open: wizardOpen } = useConnectWizard();
  const { deleteOpen } = useConversationMenu();
  const { renameOpen, deleteOpen: bookDeleteOpen } = useLibrary();
  const focus = useActiveElement();
  const modalActive = computed(
    () =>
      !!focus.value?.closest('[role="dialog"],[role="alertdialog"]') ||
      settingsOpen.value ||
      wizardOpen.value ||
      deleteOpen.value ||
      renameOpen.value ||
      bookDeleteOpen.value,
  );
  // Leave formatting and link shortcuts to the note editor.
  const inEditor = computed(
    () => !!focus.value?.closest('[contenteditable="true"]'),
  );
  const jumps = Object.fromEntries(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
      `meta_${n}`,
      { usingInput: true, handler: () => jump(n) },
    ]),
  );
  const global = {
    meta_n: { usingInput: true, handler: () => create() },
    meta_t: { usingInput: true, handler: () => create({ newTab: true }) },
    meta_shift_n: {
      usingInput: true,
      handler: () => openLibrary({ newTab: true }),
    },
    meta_w: { usingInput: true, handler: () => closeTab(activeTabId.value) },
    ctrl_tab: { usingInput: true, handler: () => cycle(1) },
    ctrl_shift_tab: { usingInput: true, handler: () => cycle(-1) },
    ...jumps,
    "meta_,": { usingInput: true, handler: openSettings },
  };
  const palette = {
    meta_k: {
      usingInput: true,
      handler: () => {
        if (paletteOpen.value) paletteOpen.value = false;
        else openPalette();
      },
    },
  };
  const all = {
    ...global,
    ...palette,
    meta_b: { usingInput: true, handler: toggleSidebar },
  };
  defineShortcuts(
    computed(() => {
      if (paletteOpen.value) return palette;
      if (modalActive.value) return {};
      return inEditor.value ? global : all;
    }),
  );
}
