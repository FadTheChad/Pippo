<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import ChatView from "../../components/ChatView.vue";

const route = useRoute();
const draftId = computed(() => {
  const id = (route.params as Record<string, unknown>).draftId;
  return typeof id === "string" ? id : null;
});
</script>

<template>
  <UDashboardPanel
    id="chat"
    :ui="{
      root: 'h-full min-h-0 overflow-hidden',
      body: 'min-h-0 gap-0 overflow-hidden p-0 sm:gap-0 sm:p-0',
    }"
  >
    <template #header>
      <UDashboardNavbar>
        <template #title>
          <span class="truncate py-1 text-sm font-medium text-highlighted">
            New chat
          </span>
        </template>
      </UDashboardNavbar>
    </template>

    <template #body>
      <ChatView
        v-if="draftId"
        :key="draftId"
        :draft-id="draftId"
        class="h-full min-h-0"
      />
    </template>
  </UDashboardPanel>
</template>
