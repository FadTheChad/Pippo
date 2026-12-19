<script setup lang="ts">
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
import { useAppShortcuts } from "./composables/useAppShortcuts";
import { useDefaultModel } from "./composables/useChatModel";
import { useCommandPalette } from "./composables/useCommandPalette";
import { useConversationMenu } from "./composables/useConversationMenu";
import { useConversations } from "./composables/useConversations";
import { useLibrary } from "./composables/useLibrary";
import { useNoteJobs } from "./composables/useNoteJobs";
import { useProviders } from "./composables/useProviders";
import { useTabs } from "./composables/useTabs";
import { useWindowState } from "./composables/useWindowState";
import { installNotifier, notifyError } from "./lib/notify";

installNotifier(useToast());
const { conversations, load, loaded: chatsLoaded } = useConversations();
const { tabs, activeTab, restore } = useTabs();
useAppearance();
useAppShortcuts();
const { paletteOpen, term, loading, groups } = useCommandPalette();
const { load: loadProviders } = useProviders();
const { loadDefault } = useDefaultModel();
const {
  books,
  load: loadBooks,
  loaded: booksLoaded,
  refreshNoteCount,
  deleteOpen: bookDeleteOpen,
  deleteTarget: bookDeleteTarget,
  confirmDelete: confirmBookDelete,
  renameOpen: bookRenameOpen,
  renameTitle: bookRenameTitle,
  renaming: bookRenaming,
  confirmRename: confirmBookRename,
} = useLibrary();
const { onFinished } = useNoteJobs();
onFinished((n) => refreshNoteCount(n.bookId));
const { deleteOpen, deleteTarget, confirmDelete } = useConversationMenu();
const { isTauri, isMac, maximized, fullscreen } = useWindowState();

const showResizeHandles = computed(
  () => isTauri && !isMac && !maximized.value && !fullscreen.value,
);

function onBookRenameEnter(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  event.preventDefault();
  void confirmBookRename();
}

onMounted(() => {
  void Promise.all([load(), loadBooks(), loadProviders(), loadDefault()]).catch(
    (e) => notifyError("Could not finish startup", e),
  );
});
watch(
  [chatsLoaded, booksLoaded],
  async ([chatsReady, booksReady]) => {
    if (!chatsReady || !booksReady) return;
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
        :loading="loading"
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
          maxlength="200"
          @keydown.enter="onBookRenameEnter"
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
