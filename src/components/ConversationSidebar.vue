<script setup lang="ts">
import { computed } from "vue";
import { useConversations } from "../composables/useConversations";
import { groupByDate } from "../composables/useDate";
import { useSettings } from "../composables/useSettings";
import { useShell } from "../composables/useShell";
import { useTabs } from "../composables/useTabs";
import AppLogo from "./AppLogo.vue";
import ConversationRow from "./ConversationRow.vue";

const {
  activeId,
  search,
  searching,
  searchError,
  retrySearch,
  visibleConversations,
  loadError,
  load,
  loaded,
  create,
} = useConversations();
const { openSettings } = useSettings();
const { sidebarOpen, sidebarCollapsed, paletteOpen } = useShell();
const { activeTab, openLibrary } = useTabs();

const groups = computed(() => groupByDate(visibleConversations.value));

function showLibrary(event: MouseEvent) {
  sidebarOpen.value = false;
  void openLibrary({
    newTab: event.button === 1 || event.ctrlKey || event.metaKey,
  });
}

function clearSearch(event: KeyboardEvent) {
  if (!search.value) return;
  event.preventDefault();
  event.stopPropagation();
  search.value = "";
}
</script>

<template>
  <!-- Navigation stays in #app's isolated layer; dialogs portal above it. -->
  <UDashboardSidebar
    v-model:open="sidebarOpen"
    v-model:collapsed="sidebarCollapsed"
    resizable
    collapsible
    :menu="{ portal: false }"
    :min-size="14"
    :default-size="18"
    :max-size="30"
    :ui="{
      root: 'pippo-sidebar min-h-0 bg-muted',
      body: 'gap-3 overflow-hidden p-3',
      header: 'px-3',
      footer: 'border-t border-default p-3',
      overlay: 'top-(--titlebar-height) z-40',
      content: 'top-(--titlebar-height) z-40',
    }"
  >
    <template #header="{ collapsed }">
      <template v-if="!collapsed">
        <AppLogo />
        <span class="font-display text-lg font-normal tracking-tight">
          Pippo
        </span>
        <UDashboardSidebarCollapse class="ml-auto" />
      </template>
      <UDashboardSidebarCollapse v-else class="mx-auto" />
    </template>

    <template #default="{ collapsed }">
      <UButton
        color="neutral"
        variant="soft"
        icon="i-lucide-square-pen"
        :label="collapsed ? undefined : 'New chat'"
        :aria-label="collapsed ? 'New chat' : undefined"
        :square="collapsed"
        block
        @click="create({ newTab: $event.ctrlKey || $event.metaKey })"
      >
        <template v-if="!collapsed" #trailing>
          <span class="ml-auto flex items-center gap-0.5">
            <UKbd value="meta" size="sm" />
            <UKbd value="N" size="sm" />
          </span>
        </template>
      </UButton>

      <UButton
        color="neutral"
        variant="ghost"
        active-variant="soft"
        icon="i-lucide-book-open"
        :label="collapsed ? undefined : 'Library'"
        :aria-label="collapsed ? 'Library' : undefined"
        :aria-current="activeTab?.kind === 'library' ? 'page' : undefined"
        :active="activeTab?.kind === 'library' || activeTab?.kind === 'book'"
        :square="collapsed"
        block
        :class="{ 'justify-start': !collapsed }"
        @click="showLibrary"
        @auxclick.prevent="$event.button === 1 && showLibrary($event)"
        @mousedown.middle.prevent
      />

      <UButton
        color="neutral"
        variant="ghost"
        icon="i-lucide-search"
        :label="collapsed ? undefined : 'Search workspace'"
        :aria-label="collapsed ? 'Search workspace' : undefined"
        :square="collapsed"
        block
        @click="paletteOpen = true"
      >
        <template v-if="!collapsed" #trailing>
          <span class="ml-auto flex items-center gap-0.5">
            <UKbd value="meta" size="sm" />
            <UKbd value="K" size="sm" />
          </span>
        </template>
      </UButton>
      <UInput
        v-if="!collapsed"
        v-model="search"
        :loading="searching"
        icon="i-lucide-list-filter"
        placeholder="Search chats"
        aria-label="Search chats"
        size="sm"
        variant="subtle"
        class="w-full"
        @keydown.esc="clearSearch"
      >
        <template #trailing>
          <UButton
            v-if="search"
            color="neutral"
            variant="link"
            size="xs"
            icon="i-lucide-x"
            aria-label="Clear search"
            @click="search = ''"
          />
        </template>
      </UInput>

      <UScrollArea v-if="!collapsed" class="-mx-1 min-h-0 flex-1 px-1">
        <UAlert
          v-if="loadError"
          title="Could not load chats"
          color="error"
          variant="subtle"
          :actions="[{label:'Retry',onClick:load}]"
        />
        <UAlert
          v-else-if="searchError"
          title="Search failed"
          :description="searchError"
          color="error"
          variant="subtle"
          :actions="[{ label: 'Try again', onClick: retrySearch }]"
        />
        <p
          v-else-if="searching || !groups.length"
          class="px-2 py-6 text-center text-xs text-muted"
          role="status"
        >
          {{
            searching ? "Searching chats…" : !loaded ? 'Loading chats…' : search.trim() ? `No results for “${search.trim()}”` : "No chats yet"
          }}
        </p>
        <section v-for="g in groups" :key="g.label" class="mb-3">
          <h3 class="px-2 pb-1 text-xs font-medium text-muted">
            {{ g.label }}
          </h3>
          <ul class="flex flex-col gap-0.5">
            <li v-for="c in g.items" :key="c.id">
              <ConversationRow :conversation="c" :active="c.id === activeId" />
            </li>
          </ul>
        </section>
      </UScrollArea>
    </template>

    <template #footer="{ collapsed }">
      <UButton
        color="neutral"
        variant="ghost"
        icon="i-lucide-settings"
        :label="collapsed ? undefined : 'Settings'"
        :aria-label="collapsed ? 'Settings' : undefined"
        :square="collapsed"
        block
        @click="openSettings()"
      >
        <template v-if="!collapsed" #trailing>
          <span class="ml-auto flex items-center gap-0.5">
            <UKbd value="meta" size="sm" />
            <UKbd value="," size="sm" />
          </span>
        </template>
      </UButton>
    </template>
  </UDashboardSidebar>
</template>
