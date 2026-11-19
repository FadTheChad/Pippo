<script setup lang="ts">
import {
  useElementSize,
  useIntervalFn,
  useNow,
  useWindowSize,
} from "@vueuse/core";
import { computed, ref, useTemplateRef, watch } from "vue";
import { useDefaultModel } from "../composables/useChatModel";
import { useChatSessions } from "../composables/useChatSessions";
import { useConversations } from "../composables/useConversations";
import { useDrafts } from "../composables/useDrafts";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { useTabs } from "../composables/useTabs";
import { greeting } from "../lib/greeting";
import { isUsable, modelLabel, resolveModel } from "../lib/models";
import { notifyError } from "../lib/notify";
import DashboardChatList from "./dashboard/DashboardChatList.vue";
import { pickLists, rowBudget } from "./dashboard/dashboard";

const DRAFT_KEY = "dashboard";

const { conversations, loaded, loadError, load, createConversation } =
  useConversations();
const { send } = useChatSessions();
const { openChat } = useTabs();
const {
  providers,
  loaded: providersLoaded,
  loadError: providersError,
  load: loadProviders,
} = useProviders();
const { defaultModel } = useDefaultModel();
const { lists } = useModels();
const { openProviderSettings } = useSettings();
const drafts = useDrafts();

// A minute is fine-grained enough for the greeting and relative times.
const now = useNow({ scheduler: (cb) => useIntervalFn(cb, 60_000) });
const headline = computed(() => greeting(now.value.getHours()));

const rootEl = useTemplateRef<HTMLElement>("rootEl");
const { width } = useElementSize(rootEl);
const { height } = useWindowSize();
const split = computed(() => width.value >= 640);

const shown = computed(() =>
  pickLists(conversations.value, {
    rows: rowBudget(height.value),
    split: split.value,
  }),
);
const hasChats = computed(
  () => shown.value.pinned.length > 0 || shown.value.recent.length > 0,
);

const model = computed(() =>
  resolveModel(null, defaultModel.value, providers.value),
);
const canSend = computed(() => providersLoaded.value && isUsable(model.value));
const provider = computed(() =>
  providers.value.find((p) => p.id === model.value?.providerId),
);

const placeholder = computed(() => {
  if (!providersLoaded.value) return "Start a chat…";
  if (!providers.value.length) return "Connect a provider to start a chat";
  if (!canSend.value) return "Choose a model in a chat to start here";
  return "Start a chat…";
});

const input = ref(drafts.get(DRAFT_KEY));
watch(input, (value) => drafts.set(DRAFT_KEY, value));

const starting = ref(false);

async function submit() {
  const text = input.value.trim();
  if (!text || !canSend.value || starting.value) return;
  starting.value = true;
  try {
    const created = await createConversation();
    if (!created) return;
    input.value = "";
    // Not awaited: the reply streams in the session while the tab opens.
    send(created.id, text).catch((e) =>
      notifyError("Could not send the message", e),
    );
    await openChat(created.id, { newTab: true });
  } finally {
    starting.value = false;
  }
}

/** A model is only chosen inside a chat, so open a blank one for that. */
async function openBlankChat() {
  const created = await createConversation();
  if (created) await openChat(created.id, { newTab: true });
}

function open(id: string, newTab: boolean) {
  void openChat(id, { newTab });
}
</script>

<template>
  <UDashboardPanel
    id="dashboard"
    :ui="{
      root: 'h-full min-h-0 overflow-hidden',
      body: 'min-h-0 gap-0 overflow-hidden p-0 sm:gap-0 sm:p-0',
    }"
  >
    <template #body>
      <div
        ref="rootEl"
        class="flex h-full min-h-0 flex-col overflow-hidden bg-default px-5 sm:px-8"
      >
        <div
          class="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col gap-8 pt-[min(14vh,7rem)]"
        >
          <h1
            class="px-1 text-4xl font-light tracking-tight text-balance text-highlighted sm:text-5xl"
          >
            {{ headline }}<span class="text-primary">.</span>
          </h1>

          <UChatPrompt
            v-model="input"
            :status="starting ? 'submitted' : 'ready'"
            :disabled="!canSend"
            variant="naked"
            :rows="1"
            :maxrows="6"
            :placeholder="placeholder"
            class="acrylic rounded-2xl px-3 py-2.5 shadow-xl shadow-black/5 ring ring-default/80 transition-shadow duration-200 focus-within:shadow-2xl has-[textarea:focus-visible]:ring-primary/60 dark:shadow-black/25"
            :ui="{
              body: 'items-center gap-2 px-1',
              base: 'px-2 py-1.5 text-base/6',
              footer: 'flex items-center justify-between gap-2 px-1 pt-1',
            }"
            @submit="submit"
          >
            <template #footer>
              <USkeleton
                v-if="!providersLoaded && !providersError"
                class="h-4 w-28"
              />
              <UButton
                v-else-if="providersError"
                color="error"
                variant="ghost"
                size="xs"
                icon="i-lucide-refresh-cw"
                label="Could not load providers. Retry"
                @click="loadProviders()"
              />
              <UButton
                v-else-if="!providers.length"
                color="warning"
                variant="soft"
                size="xs"
                icon="i-lucide-plug-zap"
                label="Connect a provider"
                @click="openProviderSettings"
              />
              <UButton
                v-else-if="!canSend"
                color="neutral"
                variant="ghost"
                size="xs"
                label="Open a chat to choose a model"
                @click="openBlankChat"
              />
              <span
                v-else-if="model"
                class="flex min-w-0 items-baseline gap-1.5 px-2.5 text-xs"
                title="Default model"
              >
                <span class="truncate text-muted">{{
                  modelLabel(model, lists)
                }}</span>
                <span v-if="provider" class="shrink-0 truncate text-dimmed">
                  {{ provider.name }}
                </span>
              </span>
              <UChatPromptSubmit
                :status="starting ? 'submitted' : 'ready'"
                :disabled="!canSend || !input.trim()"
                class="ml-auto rounded-xl"
              />
            </template>
          </UChatPrompt>

          <div class="min-h-0 flex-1 overflow-hidden pb-4">
            <div v-if="loadError" class="flex items-center gap-3 px-2">
              <p class="text-sm text-muted">Could not load your chats.</p>
              <UButton
                color="neutral"
                variant="outline"
                size="xs"
                label="Retry"
                @click="load()"
              />
            </div>
            <div
              v-else-if="!loaded"
              class="flex flex-col gap-3 px-2 pt-1"
              role="status"
            >
              <span class="sr-only">Loading chats…</span>
              <USkeleton class="h-3 w-16" />
              <USkeleton class="h-4 w-2/3" />
              <USkeleton class="h-4 w-1/2" />
              <USkeleton class="h-4 w-3/5" />
            </div>
            <p v-else-if="!hasChats" class="px-2 text-sm text-dimmed">
              No chats yet.
            </p>
            <div
              v-else
              class="grid gap-x-8 gap-y-5"
              :class="
                split && shown.pinned.length && shown.recent.length
                  ? 'grid-cols-2'
                  : 'grid-cols-1'
              "
            >
              <DashboardChatList
                v-if="shown.pinned.length"
                label="Pinned"
                :items="shown.pinned"
                :now="now"
                @open="open"
              />
              <DashboardChatList
                v-if="shown.recent.length"
                label="Recent"
                :items="shown.recent"
                :now="now"
                @open="open"
              />
            </div>
          </div>
        </div>

        <div
          v-if="providersLoaded && providers.length"
          class="mx-auto flex w-full max-w-3xl justify-end pb-3"
        >
          <UButton
            color="neutral"
            variant="link"
            size="xs"
            class="text-dimmed hover:text-muted"
            :label="`${providers.length} ${providers.length === 1 ? 'connection' : 'connections'}`"
            @click="openProviderSettings"
          />
        </div>
      </div>
    </template>
  </UDashboardPanel>
</template>
