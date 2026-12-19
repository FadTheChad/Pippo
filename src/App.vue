<script setup lang="ts">
import type { CommandPaletteGroup, CommandPaletteItem } from "@nuxt/ui";
import { useActiveElement } from "@vueuse/core";
import { computed, onMounted, watch } from "vue";
import AppStatusBar from "./components/AppStatusBar.vue";
import AppTitleBar from "./components/AppTitleBar.vue";
import ConnectWizard from "./components/ConnectWizard.vue";
import ConversationSidebar from "./components/ConversationSidebar.vue";
import ChatPage from "./components/chat/ChatPage.vue";
import DeleteConfirmModal from "./components/DeleteConfirmModal.vue";
import SettingsModal from "./components/SettingsModal.vue";
import WindowResizeHandles from "./components/WindowResizeHandles.vue";
import { useAppearance } from "./composables/useAppearance";
import { useDefaultModel } from "./composables/useChatModel";
import { useConnectWizard } from "./composables/useConnectWizard";
import { useConversationMenu } from "./composables/useConversationMenu";
import { useConversations } from "./composables/useConversations";
import { useLibrary } from "./composables/useLibrary";
import { useNoteJobs } from "./composables/useNoteJobs";
import { useProviders } from "./composables/useProviders";
import { useSettings } from "./composables/useSettings";
import { useShell } from "./composables/useShell";
import { useStudyNavigation } from "./composables/useStudyNavigation";
import { useTabs } from "./composables/useTabs";
import { useWindowState } from "./composables/useWindowState";
import { useWorkspaceSearch } from "./composables/useWorkspaceSearch";
import { installNotifier, notifyError } from "./lib/notify";

installNotifier(useToast());
const { conversations, load, create, select } = useConversations();
const { tabs, activeTab, closeTab, cycle, jump, openLibrary, restore } =
  useTabs();
useAppearance();
const { openSettings, settingsOpen } = useSettings();
const { load: loadProviders } = useProviders();
const { loadDefault } = useDefaultModel();
const {
  books,
  load: loadBooks,
  refreshNoteCount,
  pickAndImport,
  deleteOpen: bookDeleteOpen,
  deleteTarget: bookDeleteTarget,
  confirmDelete: confirmBookDelete,
  renameOpen: bookRenameOpen,
  renameTitle: bookRenameTitle,
  renaming: bookRenaming,
  confirmRename: confirmBookRename,
} = useLibrary();
const { paletteOpen, toggleSidebar } = useShell();
const search = useWorkspaceSearch();
const { term } = search;
const { openSource } = useStudyNavigation();
const { open: wizardOpen } = useConnectWizard();
const { onFinished } = useNoteJobs();
onFinished((n) => refreshNoteCount(n.bookId));
const { deleteOpen, deleteTarget, confirmDelete } = useConversationMenu();
const { isTauri, isMac, maximized, fullscreen } = useWindowState();

const showResizeHandles = computed(
  () => isTauri && !isMac && !maximized.value && !fullscreen.value,
);

const groups = computed<CommandPaletteGroup<CommandPaletteItem>[]>(() => [
  {
    id: "chats",
    label: "Chats",
    ignoreFilter: !!term.value.trim(),
    items: (term.value.trim() ? search.chats.value : conversations.value).map(
      (c) => ({
        label: c.title || "Untitled",
        icon: c.pinned ? "i-lucide-pin" : "i-lucide-message-square",
        onSelect: () => select(c.id),
      }),
    ),
  },
  {
    id: "books",
    label: "Books",
    items: books.value.map((b) => ({
      label: b.title,
      description: b.author ?? undefined,
      icon: "i-lucide-book-open",
      onSelect: () => openSource(b.id, null, null),
    })),
  },
  {
    id: "notes",
    label: "Notes",
    ignoreFilter: true,
    items: search.notes.value.map((n) => ({
      label: n.title,
      suffix: books.value.find((b) => b.id === n.bookId)?.title,
      icon: "i-lucide-notebook",
      onSelect: () => openSource(n.bookId, null, null, n.id),
    })),
  },
  ...(search.error.value
    ? [
        {
          id: "failed",
          ignoreFilter: true,
          items: [
            {
              label: "Retry search",
              description: search.error.value,
              onSelect: (e: Event) => {
                e.preventDefault();
                search.retry();
              },
            },
          ],
        },
      ]
    : []),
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
      {
        label: "Open library",
        icon: "i-lucide-book-open",
        kbds: ["meta", "shift", "n"],
        onSelect: () => openLibrary(),
      },
      {
        label: "Import PDF",
        icon: "i-lucide-upload",
        onSelect: importPdf,
      },
      {
        label: "Close tab",
        icon: "i-lucide-x",
        kbds: ["meta", "w"],
        onSelect: () => closeActive(),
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

function closeActive() {
  if (activeTab.value) void closeTab(activeTab.value.id);
}

async function importPdf() {
  await openLibrary();
  await pickAndImport();
}

const jumps = Object.fromEntries(
  [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [
    `meta_${n}`,
    { usingInput: true, handler: () => jump(n) },
  ]),
);

const focus = useActiveElement();
// The note editor owns formatting and link shortcuts while it has focus.
const inEditor = computed(
  () => !!focus.value?.closest('[contenteditable="true"]'),
);
const modalActive = computed(
  () =>
    !!focus.value?.closest('[role="dialog"],[role="alertdialog"]') ||
    settingsOpen.value ||
    wizardOpen.value ||
    paletteOpen.value ||
    deleteOpen.value ||
    bookRenameOpen.value ||
    bookDeleteOpen.value,
);
defineShortcuts(
  computed(() =>
    modalActive.value
      ? {}
      : {
          // A draft in the current tab; T always opens a new tab.
          meta_n: { usingInput: true, handler: () => create() },
          meta_t: { usingInput: true, handler: () => create({ newTab: true }) },
          meta_shift_n: {
            usingInput: true,
            handler: () => openLibrary({ newTab: true }),
          },
          meta_w: { usingInput: true, handler: closeActive },
          ctrl_tab: { usingInput: true, handler: () => cycle(1) },
          ctrl_shift_tab: { usingInput: true, handler: () => cycle(-1) },
          ...jumps,
          "meta_,": { usingInput: true, handler: () => openSettings() },
          ...(!inEditor.value && {
            meta_b: { usingInput: true, handler: () => toggleSidebar() },
          }),
        },
  ),
);
defineShortcuts(
  computed(() =>
    (modalActive.value || inEditor.value) && !paletteOpen.value
      ? {}
      : {
          meta_k: {
            usingInput: true,
            handler: () => (paletteOpen.value = !paletteOpen.value),
          },
        },
  ),
);

onMounted(() => {
  void Promise.all([load(), loadBooks(), loadProviders(), loadDefault()]).catch(
    (e) => notifyError("Could not finish startup", e),
  );
});
watch(
  [useConversations().loaded, useLibrary().loaded],
  async ([chatsLoaded, booksLoaded]) => {
    if (!chatsLoaded || !booksLoaded) return;
    const chatIds = new Set(conversations.value.map((chat) => chat.id));
    const bookIds = new Set(books.value.map((book) => book.id));
    await restore(
      (id) => chatIds.has(id),
      (id) => bookIds.has(id),
    );
  },
  { immediate: true },
);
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
      class="top-(--titlebar-height) bottom-8"
    >
      <ConversationSidebar />
      <!-- Keyed by tab, so a draft becoming its chat does not fade. -->
      <div class="relative grid min-h-0 min-w-0 flex-1 overflow-hidden">
        <RouterView v-slot="{ Component }">
          <Transition
            name="pippo-page"
            @before-leave="el=>{el.setAttribute('inert','');el.removeAttribute('id')}"
          >
            <div
              :key="activeTab?.kind==='book'?`book:${activeTab.bookId}`:activeTab?.kind==='library'?'library':activeTab?.id"
              :id="`panel-${activeTab?.id}`"
              role="tabpanel"
              :aria-labelledby="`tab-${activeTab?.id}`"
              class="col-start-1 row-start-1 flex min-h-0 min-w-0"
            >
              <ChatPage
                v-if="activeTab?.kind==='draft'||activeTab?.kind==='chat'"
                :tab="activeTab"
              />
              <component v-else :is="Component" />
            </div>
          </Transition>
        </RouterView>
        <div
          v-for="tab in tabs.filter(t=>t.id!==activeTab?.id)"
          :key="tab.id"
          :id="`panel-${tab.id}`"
          :aria-labelledby="`tab-${tab.id}`"
          role="tabpanel"
          hidden
        />
      </div>
      <UDashboardSearch
        shortcut=""
        v-model:open="paletteOpen"
        v-model:search-term="term"
        :loading="search.loading.value"
        :groups="groups"
        placeholder="Search chats, books, notes and actions…"
      />
    </UDashboardGroup>
    <AppStatusBar />

    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete chat?"
      :description="`“${deleteTarget?.title ?? ''}” and its messages will be permanently deleted.`"
      @confirm="confirmDelete"
    />
    <DeleteConfirmModal
      v-model:open="bookDeleteOpen"
      title="Delete book?"
      :description="`“${bookDeleteTarget?.title ?? ''}”, its notes and its imported PDF will be permanently deleted.`"
      @confirm="confirmBookDelete"
    />
    <UModal
      v-model:open="bookRenameOpen"
      title="Rename book"
      :ui="{ footer: 'justify-end' }"
    >
      <template #body>
        <UInput
          v-model="bookRenameTitle"
          aria-label="Book title"
          @keydown.enter.prevent="confirmBookRename"
        />
      </template>
      <template #footer>
        <UButton
          color="neutral"
          variant="outline"
          @click="bookRenameOpen = false"
        >
          Cancel
        </UButton>
        <UButton
          :loading="bookRenaming"
          :disabled="!bookRenameTitle.trim()"
          @click="confirmBookRename"
        >
          Rename
        </UButton>
      </template>
    </UModal>
    <SettingsModal />
    <ConnectWizard />
  </UApp>
</template>
