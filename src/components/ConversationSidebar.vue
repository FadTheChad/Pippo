<script setup lang="ts">
import { computed, watch } from "vue";
import { useConversations } from "../composables/useConversations";
import { groupByDate } from "../composables/useDate";
import { useSettings } from "../composables/useSettings";
import { useDialogFocus, useShell } from "../composables/useShell";
import { useTabs } from "../composables/useTabs";
import AppLogo from "./AppLogo.vue";
import ConversationRow from "./ConversationRow.vue";

const {
  activeId,
  search: query,
  searching,
  searchError,
  retrySearch,
  searchMatches,
  visibleConversations,
  loadError,
  load,
  loaded,
  create,
} = useConversations();
const { openSettings } = useSettings();
const { sidebarOpen, sidebarCollapsed, isDesktop, openPalette } = useShell();
const restoreSidebarFocus = useDialogFocus(() => sidebarOpen.value);
const { activeTab, openLibrary } = useTabs();

const inLibrary = computed(
  () => activeTab.value?.kind === "library" || activeTab.value?.kind === "book",
);
const term = computed(() => query.value.trim());
const matchPattern = computed(() => {
  if (!term.value) return;
  return new RegExp(term.value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "iu");
});
const groups = computed(() => {
  const items = visibleConversations.value;
  if (!term.value) return groupByDate(items);
  if (!items.length) return [];
  const label = `${items.length} ${items.length === 1 ? "conversation" : "conversations"}`;
  return [{ label, items }];
});

function showLibrary(event: MouseEvent) {
  sidebarOpen.value = false;
  void openLibrary({
    newTab: event.button === 1 || event.ctrlKey || event.metaKey,
  });
}

watch([isDesktop, sidebarCollapsed, sidebarOpen], () => {
  query.value = "";
});

function onSearchEscape(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) {
    event.stopPropagation();
    return;
  }
  if (!query.value) return;
  event.stopPropagation();
  event.preventDefault();
  clearSearch(event);
}

function clearSearch(event: Event) {
  query.value = "";
  // Use the active sidebar, not the hidden desktop copy.
  (event.currentTarget as HTMLElement)
    .closest("search")
    ?.querySelector("input")
    ?.focus();
}
</script>

<template>
  <!-- Navigation stays in #app's isolated layer; dialogs portal above it. -->
  <UDashboardSidebar
    v-model:open="sidebarOpen"
    v-model:collapsed="sidebarCollapsed"
    resizable
    collapsible
    :menu="{ portal: false, content: { onCloseAutoFocus: restoreSidebarFocus } }"
    :min-size="14"
    :default-size="18"
    :max-size="30"
    :ui="{
      root: 'pippo-sidebar min-h-0 bg-muted',
      body: '@container gap-1 overflow-hidden p-3 [@media(max-height:34rem)]:py-1',
      header: 'px-3 [@media(max-height:34rem)]:h-11',
      footer: 'border-t border-default p-3 [@media(max-height:34rem)]:py-1',
      overlay: 'top-(--titlebar-height) bottom-8 z-40',
      content: 'top-(--titlebar-height) bottom-8 z-40',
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
        icon="i-lucide-command"
        :label="collapsed ? undefined : 'Search workspace'"
        :aria-label="collapsed ? 'Search workspace' : undefined"
        :square="collapsed"
        block
        :class="{ 'justify-start': !collapsed }"
        @click="openPalette"
      >
        <template v-if="!collapsed" #trailing>
          <span class="ml-auto hidden items-center gap-0.5 @min-[14rem]:flex">
            <UKbd value="meta" size="sm" />
            <UKbd value="K" size="sm" />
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
        :active="inLibrary"
        :square="collapsed"
        block
        :class="[
          { 'justify-start': !collapsed },
          inLibrary
            ? 'bg-selected text-highlighted hover:bg-selected'
            : 'hover:bg-hover',
        ]"
        @click="showLibrary"
        @auxclick.prevent="$event.button === 1 && showLibrary($event)"
        @mousedown.middle.prevent
      />

      <template v-if="!collapsed">
        <h2
          class="mt-2 border-t border-default pt-3 pb-1 pl-2 text-base font-semibold tracking-tight"
        >
          Chats
        </h2>
        <search class="mb-1 shrink-0" @keydown.esc="onSearchEscape">
          <UInput
            v-model="query"
            :loading="searching"
            leading-icon="i-lucide-search"
            placeholder="Search chats"
            aria-label="Search chats"
            aria-description="Search titles and messages in this list"
            autocomplete="off"
            size="sm"
            variant="outline"
            class="w-full"
            :ui="{ base: 'h-8', trailing: 'pe-0.5' }"
          >
            <template v-if="query" #trailing>
              <UButton
                color="neutral"
                variant="ghost"
                size="xs"
                class="compact-action"
                icon="i-lucide-x"
                aria-label="Clear search"
                @mousedown.prevent
                @click="clearSearch"
              />
            </template>
          </UInput>
        </search>
      </template>

      <UScrollArea v-if="!collapsed" class="-mx-1 min-h-0 flex-1 px-1">
        <UAlert
          v-if="!term && loadError"
          title="Could not load chats"
          color="error"
          variant="subtle"
          :actions="[{label:'Retry',onClick:load}]"
        />
        <UAlert
          v-else-if="searchError"
          title="Could not search chats"
          :description="searchError"
          :ui="{ description: 'wrap-anywhere' }"
          color="error"
          variant="subtle"
          :actions="[{ label: 'Try again', onClick: retrySearch }]"
        />
        <p
          v-else-if="searching || !groups.length"
          class="px-2 py-6 text-center text-xs wrap-anywhere text-muted"
          role="status"
        >
          {{
            searching ? "Searching chats…" : term ? "No matches in titles or messages" : !loaded ? "Loading chats…" : "No chats yet"
          }}
        </p>
        <section v-for="g in groups" :key="g.label" class="mb-3">
          <h3 class="px-2 pb-1 text-xs font-medium text-muted">
            {{ g.label }}
          </h3>
          <ul class="flex flex-col gap-0.5">
            <li v-for="c in g.items" :key="c.id">
              <ConversationRow
                :conversation="c"
                :active="c.id === activeId"
                :hit="searchMatches?.get(c.id)"
                :pattern="matchPattern"
              />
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
