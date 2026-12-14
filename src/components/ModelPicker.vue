<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { ModelRef } from "../bindings";
import { useChatModel } from "../composables/useChatModel";
import { useConnectWizard } from "../composables/useConnectWizard";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { buildPickerGroups, modelLabel } from "../lib/models";

// Without a chat, the picker shows and sets the default for new chats.
const props = defineProps<{
  conversationId?: string;
  hideConnect?: boolean;
  disabled?: boolean;
}>();

const { providers, loaded } = useProviders();
const { lists, listModels } = useModels();
const { start: connect } = useConnectWizard();
const { openProviderSettings } = useSettings();
const { model, pick, picking } = useChatModel(() => props.conversationId);

const open = defineModel<boolean>("open", { default: false });
const search = ref("");

const provider = computed(() =>
  providers.value.find((p) => p.id === model.value?.providerId),
);
const label = computed(() =>
  model.value?.model ? modelLabel(model.value, lists) : "Choose a model",
);

function loadAll(refresh = false) {
  for (const p of providers.value) void listModels(p.id, refresh);
}

watch(open, (isOpen) => {
  if (isOpen) loadAll();
  else search.value = "";
});

async function choose(m: ModelRef) {
  open.value = false;
  await pick(m);
}

function manage() {
  open.value = false;
  openProviderSettings();
}

// Long catalogs are virtualized instead of capped: every model stays reachable.
// Reka UI flattens groups when virtualizing, so small lists keep their labels.
const many = computed(
  () =>
    providers.value.reduce(
      (total, p) => total + (lists[p.id]?.models.length ?? 0),
      0,
    ) > 50,
);

const groups = computed(() =>
  buildPickerGroups({
    providers: providers.value,
    lists,
    current: model.value,
    search: search.value,
    onPick: choose,
    onRetry: (id) => void listModels(id, true),
    onRefresh: () => loadAll(true),
    onManage: manage,
  }),
);
</script>

<template>
  <UButton
    v-if="loaded && !providers.length && !hideConnect"
    color="warning"
    variant="soft"
    size="xs"
    icon="i-lucide-plug-zap"
    label="Connect a provider"
    @click="connect(conversationId)"
  />
  <UPopover
    v-else-if="loaded && providers.length"
    v-model:open="open"
    :content="{ side: 'top', align: 'start', sideOffset: 6 }"
    :ui="{ content: 'w-80 max-w-[calc(100vw-2rem)]' }"
  >
    <UButton
      color="neutral"
      variant="ghost"
      size="xs"
      trailing-icon="i-lucide-chevrons-up-down"
      :aria-label="`${conversationId ? 'Model' : 'Default model'}: ${label}${provider ? ` (${provider.name})` : ''}. Change model`"
      :loading="picking"
      :disabled="disabled"
      class="max-w-64 min-w-0"
      :ui="{ trailingIcon: 'size-3.5 text-dimmed' }"
    >
      <span class="truncate" :class="model?.model ? '' : 'text-muted'">
        {{ label }}
      </span>
      <span v-if="provider" class="max-w-[45%] truncate text-muted">
        {{ provider.name }}
      </span>
    </UButton>

    <template #content>
      <UCommandPalette
        v-model:search-term="search"
        :groups="groups"
        :fuse="{ resultLimit: 1000 }"
        :virtualize="many ? { estimateSize: 32, overscan: 12 } : false"
        preserve-group-order
        size="sm"
        placeholder="Search models…"
        :class="many ? 'h-96' : 'max-h-96'"
        :ui="{ input: '[&>input]:h-9 [&>input]:text-sm', label: 'text-muted font-medium' }"
      />
    </template>
  </UPopover>
</template>
