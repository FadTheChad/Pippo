<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useConversationMenu } from "../../composables/useConversationMenu";
import { useConversations } from "../../composables/useConversations";
import {
  type ChatTab,
  type DraftTab,
  useTabs,
} from "../../composables/useTabs";
import ChatView from "../ChatView.vue";
import InlineRename from "../InlineRename.vue";

const props = defineProps<{ tab: DraftTab | ChatTab }>();
const viewKey = ref(props.tab.id);
watch(
  () => props.tab,
  (next, old) => {
    if (
      old.kind === "draft" &&
      next.kind === "chat" &&
      promoted === next.conversationId
    )
      return;
    viewKey.value =
      next.kind === "chat" ? next.conversationId : `new:${next.id}`;
  },
);
let promoted = "";

const { closeChat } = useTabs();
const { activeId, activeConversation, loaded, rename } = useConversations();
const { items, renameRequest } = useConversationMenu();

const editing = ref(false);

const menu = computed(() =>
  activeConversation.value
    ? items(activeConversation.value, () => {
        editing.value = true;
      })
    : [],
);

watch(
  [loaded, activeConversation],
  ([isLoaded, conversation]) => {
    if (isLoaded && !conversation && activeId.value) {
      void closeChat(activeId.value);
    }
  },
  { immediate: true },
);

watch(activeId, () => {
  editing.value = false;
});

// After the reset above, so a request that switched chats still applies.
watch(
  [renameRequest, activeConversation],
  ([request, conversation]) => {
    if (request && request === conversation?.id) {
      renameRequest.value = null;
      editing.value = true;
    }
  },
  { immediate: true },
);

async function commit(value: string) {
  editing.value = false;
  if (activeId.value) await rename(activeId.value, value);
}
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
      <UDashboardNavbar
        class="h-10 px-3 sm:px-4"
        :class="{'lg:hidden':tab.kind==='draft'}"
      >
        <template #title>
          <InlineRename
            v-if="editing && activeConversation"
            class="w-64 max-w-full"
            :model-value="activeConversation.title"
            @commit="commit"
            @cancel="editing = false"
          />
          <button
            v-else-if="activeConversation"
            type="button"
            class="truncate-label max-w-full rounded-md px-2 py-1 text-sm font-semibold text-highlighted transition-colors hover:bg-hover"
            :title="`Rename chat: ${activeConversation.title || 'New chat'}`"
            :disabled="!activeConversation"
            @click="editing = true"
          >
            {{ activeConversation?.title || "New chat" }}
          </button>
        </template>
        <template #right>
          <UDropdownMenu
            v-if="activeConversation"
            :items="menu"
            :content="{ align: 'end' }"
          >
            <UButton
              color="neutral"
              variant="ghost"
              icon="i-lucide-ellipsis"
              aria-label="Chat actions"
            />
          </UDropdownMenu>
        </template>
      </UDashboardNavbar>
    </template>

    <template #body>
      <div class="relative grid h-full min-h-0">
        <Transition
          name="pippo-page"
          @before-leave="el=>el.setAttribute('inert','')"
          ><ChatView
            :key="viewKey"
            :conversation-id="tab.kind==='chat'?tab.conversationId:undefined"
            :draft-id="tab.kind==='draft'?tab.id:undefined"
            @promoting="promoted=$event"
            class="col-start-1 row-start-1 h-full min-h-0"
          /></Transition
        >
      </div>
    </template>
  </UDashboardPanel>
</template>
