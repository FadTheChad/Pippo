<script setup lang="ts">
import { computed, ref, useId, watch } from "vue";
import type { ModelRef } from "../bindings";
import { useChatModel } from "../composables/useChatModel";
import { useConnectWizard } from "../composables/useConnectWizard";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { buildPickerGroups, manualModelGroup, modelLabel } from "../lib/models";

// Without a chat, the picker shows and sets the default for new chats.
const props = defineProps<{
  conversationId?: string;
  hideConnect?: boolean;
  disabled?: boolean;
  size?: "xs" | "sm" | "md";
}>();

const { providers, loaded, loading, loadError, load } = useProviders();
const { lists, listModels } = useModels();
const { start: connect } = useConnectWizard();
const { openProviderSettings } = useSettings();
const { model, pick, picking, pickError } = useChatModel(
  () => props.conversationId,
);

const open = defineModel<boolean>("open", { default: false });
const triggerId = useId();
const search = ref("");
const provider = computed(() =>
  providers.value.find((p) => p.id === model.value?.providerId),
);
const label = computed(() =>
  model.value?.model ? modelLabel(model.value, lists) : "Choose a model",
);

function startConnection() {
  connect(props.conversationId, () =>
    document.querySelector<HTMLElement>(`[data-model-trigger="${triggerId}"]`),
  );
}

function clearSearch(event: MouseEvent) {
  search.value = "";
  (event.currentTarget as HTMLElement)
    .closest('[data-slot="input"]')
    ?.querySelector("input")
    ?.focus();
}

function loadAll(refresh = false) {
  for (const p of providers.value) void listModels(p.id, refresh);
}

watch(open, (isOpen) => {
  pickError.value = "";
  if (isOpen) loadAll();
  else search.value = "";
});

async function choose(m: ModelRef) {
  if (picking.value) return;
  if (await pick(m)) open.value = false;
}

function manage() {
  open.value = false;
  openProviderSettings();
}

function onEscape(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229) {
    e.preventDefault();
    return;
  }
  if (!search.value) return;
  e.preventDefault();
  search.value = "";
}

// Keep search and actions outside the scrolling virtual viewport.
const options = computed(() => ({
  providers: providers.value,
  lists,
  current: model.value,
  onPick: choose,
  onRetry: (id: string) => void listModels(id, true),
}));
const catalog = computed(() => buildPickerGroups(options.value));
const groups = computed(() => {
  if (!search.value.trim()) return catalog.value;
  const manual = manualModelGroup(options.value, search.value);
  // A retry must not intercept Enter while the user is typing an ID.
  return [
    ...catalog.value.filter((g) => !g.ignoreFilter),
    ...(manual ? [manual] : []),
    ...catalog.value.filter((g) => g.ignoreFilter),
  ];
});
const count = computed(() =>
  groups.value.reduce((n, g) => n + (g.items?.length ?? 0), 0),
);
const refreshing = computed(() =>
  providers.value.some((p) => lists[p.id]?.loading),
);
</script>

<template>
  <UButton
    v-if="loadError && !providers.length"
    color="neutral"
    variant="outline"
    :size="size ?? 'xs'"
    icon="i-lucide-refresh-cw"
    label="Retry loading providers"
    :title="loadError"
    @click="load"
  />
  <span
    v-else-if="!loaded && !providers.length"
    role="status"
    class="text-xs text-muted"
    >Loading providers…</span
  >
  <UButton
    v-else-if="!providers.length && !hideConnect"
    :data-model-trigger="triggerId"
    color="neutral"
    variant="outline"
    :size="size ?? 'xs'"
    icon="i-lucide-plug-zap"
    label="Connect a provider"
    :disabled="disabled || loading"
    @click="startConnection"
  />
  <UPopover
    v-else-if="providers.length"
    v-model:open="open"
    :dismissible="!picking"
    :content="{ side: 'top', align: 'start', sideOffset: 6, collisionPadding: 10, onEscapeKeyDown: onEscape }"
    :ui="{ content: 'w-88 max-w-[calc(100vw-2rem)] overflow-hidden' }"
  >
    <UButton
      :data-model-trigger="triggerId"
      color="neutral"
      :variant="size ? 'outline' : 'ghost'"
      :size="size ?? 'xs'"
      trailing-icon="i-lucide-chevrons-up-down"
      :aria-label="`${conversationId ? 'Model' : 'Default model'}: ${label}${provider ? ` (${provider.name})` : ''}. Change model`"
      :title="[label, model?.model !== label ? model?.model : null, provider?.name].filter(Boolean).join(' · ')"
      :loading="picking"
      :disabled="disabled"
      class="max-w-64 min-w-0"
      :ui="{ trailingIcon: 'size-3.5 text-muted' }"
    >
      <span class="truncate">{{ label }}</span>
      <span v-if="provider" class="max-w-[45%] truncate text-muted">{{
        provider.name
      }}</span>
    </UButton>

    <template #content>
      <UCommandPalette
        v-model:search-term="search"
        :groups="groups"
        :fuse="{ resultLimit: count }"
        :virtualize="count > 50 ? { estimateSize: 32, overscan: 12 } : false"
        :loading="picking"
        preserve-group-order
        size="sm"
        placeholder="Search models or enter a model ID…"
        class="max-h-[min(24rem,var(--reka-popover-content-available-height))]"
        :ui="{
          input: 'shrink-0 [&>input]:h-9 [&>input]:text-sm [&>input]:pe-9',
          content: 'min-h-0',
          viewport: 'min-h-0 overscroll-contain',
          label: 'truncate text-muted font-medium',
          item: 'min-h-8 data-highlighted:before:bg-selected',
          itemLabel: 'flex items-baseline gap-1 space-x-0',
          itemLabelPrefix: 'max-w-[32%] truncate text-muted',
          itemLabelBase: 'truncate',
          itemLabelSuffix: 'max-w-[45%] truncate text-muted',
          footer: 'shrink-0',
        }"
      >
        <template v-if="search" #close>
          <UButton
            color="neutral"
            variant="ghost"
            size="xs"
            icon="i-lucide-x"
            aria-label="Clear search"
            class="compact-action"
            @click="clearSearch"
          />
        </template>
        <template #footer>
          <p
            v-if="pickError"
            role="alert"
            class="max-h-14 overflow-y-auto px-2 py-1 text-xs wrap-anywhere text-error"
          >
            {{ pickError }}
          </p>
          <div class="flex items-center justify-between gap-2">
            <UButton
              color="neutral"
              variant="ghost"
              size="sm"
              label="Manage providers"
              :disabled="picking"
              @click="manage"
            />
            <UButton
              color="neutral"
              variant="ghost"
              size="xs"
              icon="i-lucide-refresh-cw"
              aria-label="Refresh models"
              title="Refresh models"
              class="compact-action"
              :loading="refreshing"
              :disabled="picking"
              @click="loadAll(true)"
            />
          </div>
        </template>
      </UCommandPalette>
    </template>
  </UPopover>
</template>
