<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import ChatHeader from "../components/ChatHeader.vue";
import ChatView from "../components/ChatView.vue";
import ConversationSidebar from "../components/ConversationSidebar.vue";
import SettingsModal from "../components/SettingsModal.vue";
import { useConversations } from "../composables/useConversations";

const { activeId, load } = useConversations();
const settingsOpen = ref(false);
const sidebarOpen = ref(true);
const ready = ref(false);

function onKey(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key === ",") {
    e.preventDefault();
    settingsOpen.value = true;
  }
}

onMounted(async () => {
  window.addEventListener("keydown", onKey);
  await load();
  ready.value = true;
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="flex h-screen w-screen overflow-hidden bg-default">
    <aside
      v-show="sidebarOpen"
      class="h-full w-72 shrink-0 border-r border-default bg-muted"
    >
      <ConversationSidebar @open-settings="settingsOpen = true" />
    </aside>

    <main class="flex h-full min-w-0 flex-1 flex-col">
      <ChatHeader @toggle-sidebar="sidebarOpen = !sidebarOpen" />
      <ChatView
        v-if="ready && activeId"
        :key="activeId"
        :conversation-id="activeId"
        class="min-h-0 flex-1"
        @open-settings="settingsOpen = true"
      />
      <div v-else class="mx-auto flex w-full max-w-3xl flex-col gap-4 p-6">
        <USkeleton class="h-4 w-2/3" />
        <USkeleton class="h-4 w-1/2" />
        <USkeleton class="h-4 w-3/4" />
      </div>
    </main>

    <SettingsModal v-model:open="settingsOpen" />
  </div>
</template>
