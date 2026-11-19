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
import { useWindowState } from "./composables/useWindowState";
import { installNotifier } from "./lib/notify";

installNotifier(useToast());
const { conversations, load, create, select } = useConversations();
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

defineShortcuts({
  meta_n: { usingInput: true, handler: () => create() },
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
