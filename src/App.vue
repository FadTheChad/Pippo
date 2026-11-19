<script setup lang="ts">
import type { CommandPaletteGroup, CommandPaletteItem } from "@nuxt/ui";
import { computed, onMounted } from "vue";
import AppTitleBar from "./components/AppTitleBar.vue";
import ConversationSidebar from "./components/ConversationSidebar.vue";
import DeleteConfirmModal from "./components/DeleteConfirmModal.vue";
import SettingsModal from "./components/SettingsModal.vue";
import WindowResizeHandles from "./components/WindowResizeHandles.vue";
import { useAppearance } from "./composables/useAppearance";
import { useDefaultModel } from "./composables/useChatModel";
import { useConversationMenu } from "./composables/useConversationMenu";
import { useConversations } from "./composables/useConversations";
import { useProviders } from "./composables/useProviders";
import { useSettings } from "./composables/useSettings";
import { useShell } from "./composables/useShell";
import { useTabs } from "./composables/useTabs";
import { useWindowState } from "./composables/useWindowState";
import { installNotifier } from "./lib/notify";

installNotifier(useToast());
const { conversations, load, create, select } = useConversations();
const { activeTab, closeTab, cycle, jump } = useTabs();
useAppearance();
const { openSettings } = useSettings();
const { load: loadProviders } = useProviders();
const { loadDefault } = useDefaultModel();
const { paletteOpen, toggleSidebar } = useShell();
const { deleteOpen, deleteTarget, confirmDelete } = useConversationMenu();
const { isTauri, isMac, maximized, fullscreen } = useWindowState();

const showResizeHandles = computed(
  () => isTauri && !isMac && !maximized.value && !fullscreen.value,
);

const groups = computed<CommandPaletteGroup<CommandPaletteItem>[]>(() => [
  {
    id: "chats",
    label: "Chats",
    items: conversations.value.map((c) => ({
      label: c.title || "Untitled",
      icon: c.pinned ? "i-lucide-pin" : "i-lucide-message-square",
      onSelect: () => select(c.id),
    })),
  },
  {
    id: "actions",
    label: "Actions",
    items: [
      {
        label: "New chat",
        icon: "i-lucide-square-pen",
        kbds: ["meta", "n"],
        onSelect: () => create(),
      },
      {
        label: "New tab",
        icon: "i-lucide-square-plus",
        kbds: ["meta", "t"],
        onSelect: () => create({ newTab: true }),
      },
      ...(activeTab.value && activeTab.value.kind !== "dashboard"
        ? [
            {
              label: "Close tab",
              icon: "i-lucide-x",
              kbds: ["meta", "w"],
              onSelect: () => closeActive(),
            },
          ]
        : []),
      {
        label: "Settings",
        icon: "i-lucide-settings",
        kbds: ["meta", ","],
        onSelect: () => openSettings(),
      },
      {
        label: "Toggle sidebar",
        icon: "i-lucide-panel-left",
        kbds: ["meta", "b"],
        onSelect: () => toggleSidebar(),
      },
    ],
  },
]);

function closeActive() {
  const tab = activeTab.value;
  if (tab && tab.kind !== "dashboard") void closeTab(tab.id);
}

const jumps = Object.fromEntries(
  [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
    `meta_${n}`,
    { usingInput: true, handler: () => jump(n) },
  ]),
);

defineShortcuts({
  // A draft in the current tab (a new tab from the dashboard); T: always new.
  meta_n: { usingInput: true, handler: () => create() },
  meta_t: { usingInput: true, handler: () => create({ newTab: true }) },
  meta_w: { usingInput: true, handler: closeActive },
  ctrl_tab: { usingInput: true, handler: () => cycle(1) },
  ctrl_shift_tab: { usingInput: true, handler: () => cycle(-1) },
  ...jumps,
  "meta_,": { usingInput: true, handler: () => openSettings() },
  meta_b: { usingInput: true, handler: () => toggleSidebar() },
});

onMounted(() => {
  void Promise.all([load(), loadProviders(), loadDefault()]);
});
</script>

<template>
  <UApp
    :toaster="{
      position: 'top-right',
      ui: { viewport: 'top-[calc(var(--titlebar-height)+0.5rem)]' },
    }"
  >
    <AppTitleBar />
    <WindowResizeHandles v-if="showResizeHandles" />

    <UDashboardGroup
      storage="local"
      storage-key="pippo"
      unit="rem"
      class="top-(--titlebar-height)"
    >
      <ConversationSidebar />
      <RouterView />
      <UDashboardSearch
        v-model:open="paletteOpen"
        :groups="groups"
        placeholder="Search chats and actions..."
      />
    </UDashboardGroup>

    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete chat?"
      :description="`“${deleteTarget?.title ?? ''}” and its messages will be permanently deleted.`"
      @confirm="confirmDelete"
    />
    <SettingsModal />
  </UApp>
</template>
