<script setup lang="ts">
import { useElementSize, usePreferredReducedMotion } from "@vueuse/core";
import type { UIMessage } from "ai";
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  onScopeDispose,
  ref,
  shallowRef,
  useTemplateRef,
  watch,
} from "vue";
import { useChatModel } from "../composables/useChatModel";
import {
  type ChatSession,
  useChatSessions,
} from "../composables/useChatSessions";
import { useConnectWizard } from "../composables/useConnectWizard";
import { useConversationMenu } from "../composables/useConversationMenu";
import { useConversations } from "../composables/useConversations";
import { useDraftPromotion } from "../composables/useDraftPromotion";
import { useDrafts } from "../composables/useDrafts";
import { useLibrary } from "../composables/useLibrary";
import { useProject } from "../composables/useProject";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { useTabs } from "../composables/useTabs";
import type { CommandId } from "../lib/commands";
import { lastWithRole, textOf } from "../lib/messages";
import { ChatError, errorText } from "../transport";
import ChatEmptyState from "./ChatEmptyState.vue";
import ChatMessageContent from "./ChatMessageContent.vue";
import ChatComposer from "./chat/ChatComposer.vue";
import ChatMessageActions from "./chat/ChatMessageActions.vue";
import ChatMessageEditor from "./chat/ChatMessageEditor.vue";
import ProjectReview from "./chat/ProjectReview.vue";

// A draft (`draftId`, no `conversationId`) has no chat until its first send.
const props = defineProps<{ conversationId?: string; draftId?: string }>();
const emit = defineEmits<{ promoting: [id: string] }>();

const id = ref(props.conversationId ?? null);
let draftKey = props.conversationId ?? `new:${props.draftId}`;
const contextKey = computed(() => id.value ?? `new:${props.draftId}`);
const {
  busy: projectBusy,
  reviews,
  resolve,
} = useProject(() => contextKey.value);
const { openProviderSettings, openSettings, settingsSection } = useSettings();
const { usable: hasModel, model } = useChatModel(id);
const { conversations, create, togglePin, exportMarkdown } = useConversations();
const { renameRequest } = useConversationMenu();
const { start: connect } = useConnectWizard();
const { providers } = useProviders();
const { pickAndImport } = useLibrary();
const { promptFocus, openLibrary } = useTabs();
const drafts = useDrafts();

// Retained, never stopped here: replies keep streaming after the view goes.
const sessions = useChatSessions();
const chat = shallowRef<ChatSession | null>(null);
function attach(conversationId: string) {
  sessions.retain(conversationId);
  chat.value = sessions.session(conversationId);
}
if (id.value) attach(id.value);

const { starting, start } = useDraftPromotion(() => props.draftId);
const messages = computed(() => chat.value?.messages.value ?? []);
const status = computed(
  () => chat.value?.status.value ?? (starting.value ? "submitted" : "ready"),
);
const error = computed(() => chat.value?.error.value);
const loaded = computed(() => chat.value?.loaded.value ?? true);
const loadError = computed(() => chat.value?.loadError.value ?? "");
const busy = computed(() => chat.value?.busy.value ?? false);
const locked = computed(() => chat.value?.locked.value ?? starting.value);
const stop = () => chat.value?.stop();
const clearError = () => chat.value?.clearError();
const regenerate = () => chat.value?.regenerate();
const retry = () => chat.value?.retry();
const load = () => chat.value?.load();

const input = ref(drafts.get(draftKey));
watch(input, (value) => drafts.set(draftKey, value), { flush: "sync" });

const hasStarted = ref(false);
// An open chat with messages has no centred layout to settle first.
const ready = ref(loaded.value && messages.value.length > 0);
const animate = ref(ready.value);
const editingId = ref<string | null>(null);

const rootEl = useTemplateRef<HTMLElement>("rootEl");
const scrollEl = useTemplateRef<HTMLElement>("scrollEl");
const motion = usePreferredReducedMotion();
const savedScroll = drafts.position(contextKey.value);
const dockEl = useTemplateRef<HTMLElement>("dockEl");
const heroEl = useTemplateRef<HTMLElement>("heroEl");
const promptRef = useTemplateRef<{
  focus: (end?: boolean) => void;
}>("promptRef");

const { height: rootHeight } = useElementSize(rootEl);
const { height: dockHeight } = useElementSize(dockEl, undefined, {
  box: "border-box",
});
// The dock is measured after mount. Scroll again when its padding lands,
// including when a background review is reopened in a different window size.
watch(
  [() => reviews.value.at(-1)?.revision, dockHeight],
  ([revision]) => {
    const viewport = scrollEl.value;
    if (revision && viewport) viewport.scrollTop = viewport.scrollHeight;
  },
  { flush: "post" },
);
const { height: heroHeight } = useElementSize(heroEl, undefined, {
  box: "border-box",
});

const started = computed(() => hasStarted.value || messages.value.length > 0);
const showHero = computed(() => loaded.value && !started.value);

const heroFits = computed(
  () => rootHeight.value >= dockHeight.value + heroHeight.value + 16,
);
const emptyOffset = computed(() =>
  Math.max(
    0,
    (rootHeight.value -
      dockHeight.value -
      (heroFits.value ? heroHeight.value : 0)) /
      2,
  ),
);

const dockStyle = computed(() => ({
  translate: started.value ? "0 0" : `0 ${-emptyOffset.value}px`,
}));

const streamingId = computed(() =>
  busy.value ? messages.value.at(-1)?.id : undefined,
);
const lastAssistantId = computed(() => {
  const last = messages.value.at(-1);
  return last?.role === "assistant" && last.parts.length ? last.id : undefined;
});
const lastUserId = computed(() => lastWithRole(messages.value, "user")?.id);

const modelPickerOpen = ref(false);
const commandContext = computed(() => ({
  isDraft: !props.conversationId,
  pinned: conversations.value.find((c) => c.id === id.value)?.pinned ?? false,
  canRegenerate: !!chat.value?.canSend.value && !!lastAssistantId.value,
}));

async function executeCommand(command: CommandId) {
  switch (command) {
    case "connect":
      return connect(id.value ?? undefined);
    case "model":
      if (providers.value.length) modelPickerOpen.value = true;
      else connect(id.value ?? undefined);
      return;
    case "new":
      await create();
      break;
    case "rename":
      renameRequest.value = id.value;
      return;
    case "pin":
      if (id.value) await togglePin(id.value);
      break;
    case "export":
      if (id.value) await exportMarkdown(id.value);
      break;
    case "regenerate":
      regenerate();
      break;
    case "import":
      await openLibrary();
      await pickAndImport();
      return;
    case "theme":
      openSettings();
      settingsSection.value = "themes";
      return;
    case "settings":
      return openSettings();
  }
  await nextTick();
  focusPrompt();
}

const notConfigured = computed(
  () =>
    error.value instanceof ChatError && error.value.kind === "notConfigured",
);

const errorMessage = computed(() =>
  error.value ? errorText(error.value) : "",
);
const errorTitle = computed(() => {
  const reason = error.value;
  if (!(reason instanceof ChatError)) return "Could not finish the reply";
  return {
    notConfigured: "AI provider not configured",
    database: "Could not access chat storage",
    provider: "The provider could not complete the reply",
    invalid: "Check the message or chat settings",
    notFound: "A requested item was not found",
    keychain: "Unlock your system keychain and retry",
    io: "Could not access a file",
    channelClosed: "Connection to Pippo was interrupted",
    unknown: "Could not finish the reply",
  }[reason.kind];
});

onMounted(async () => {
  await load();
  await nextTick();
  requestAnimationFrame(() => {
    if (scrollEl.value && reviews.value.length)
      scrollEl.value.scrollTop = scrollEl.value.scrollHeight;
    else if (scrollEl.value && savedScroll !== undefined)
      scrollEl.value.scrollTop = savedScroll;
    ready.value = true;
    requestAnimationFrame(() => {
      animate.value = true;
    });
  });
});

function focusPrompt(cursorAtEnd = false) {
  promptRef.value?.focus(cursorAtEnd);
}

watch(promptFocus, () => focusPrompt(true));

function onSubmit() {
  if (projectBusy.value) return;
  if (!chat.value) {
    if (hasModel.value)
      void start(input.value.trim(), (conversation, remaining) => {
        if (disposed) return;
        draftKey = conversation;
        input.value = remaining;
        id.value = conversation;
        attach(conversation);
        hasStarted.value = true;
        emit("promoting", conversation);
      });
    return;
  }
  if (!chat.value.submit(input.value)) return;
  input.value = "";
  hasStarted.value = true;
}

function cancelEdit() {
  editingId.value = null;
  // The editor unmounts; keep keyboard focus in the chat.
  nextTick(() => focusPrompt());
}

function editText(message: UIMessage) {
  const attempted = chat.value?.failedAttempt.value;
  return textOf(attempted?.id === message.id ? attempted : message);
}

function saveEdit(message: UIMessage, text: string) {
  if (chat.value?.resend(message, text)) cancelEdit();
}

let disposed = false;
onScopeDispose(() => {
  disposed = true;
  if (id.value) sessions.release(id.value);
});

onBeforeUnmount(() => {
  const el = scrollEl.value;
  if (el)
    drafts.savePosition(
      contextKey.value,
      el.scrollTop + el.clientHeight < el.scrollHeight - 16
        ? el.scrollTop
        : undefined,
    );
});
</script>

<template>
  <div
    ref="rootEl"
    class="relative h-full min-h-0 overflow-hidden bg-default"
    :style="{ '--prompt-h': `${dockHeight}px` }"
  >
    <div
      ref="scrollEl"
      class="absolute inset-0 overflow-y-auto px-4 pb-(--prompt-h) pt-6 sm:px-6"
    >
      <div class="mx-auto w-full max-w-3xl">
        <UAlert
          v-if="loadError"
          title="Could not load conversation"
          :description="loadError"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          :actions="[{ label: 'Try again', onClick: load }]"
        />
        <div v-else-if="!loaded" class="flex flex-col gap-4" role="status">
          <span class="sr-only">Loading conversation…</span>
          <USkeleton class="h-4 w-2/3" />
          <USkeleton class="h-4 w-1/2" />
        </div>

        <Transition name="chat-messages">
          <div v-if="loaded && messages.length">
            <UChatMessages
              :messages="messages"
              :status="reviews.length?'ready':motion==='reduce' && status==='submitted'?'streaming':status"
              :should-scroll-to-bottom="savedScroll===undefined"
              :should-auto-scroll="!reviews.length"
            >
              <template #viewport="{ onClick }">
                <!-- Keep the control outside the scrolling content. -->
                <Teleport v-if="rootEl" :to="rootEl">
                  <UButton
                    icon="i-lucide-arrow-down"
                    color="neutral"
                    variant="outline"
                    aria-label="Scroll to latest message"
                    class="absolute bottom-[calc(var(--prompt-h)+1rem)] left-1/2 z-10 -translate-x-1/2 rounded-full shadow-sm"
                    @click="motion==='reduce' && scrollEl ? (scrollEl.scrollTop=scrollEl.scrollHeight) : onClick()"
                  />
                </Teleport>
              </template>

              <template #indicator>
                <UChatShimmer
                  v-if="!reviews.length"
                  text="Thinking…"
                  class="text-sm"
                />
              </template>

              <template #default="{ registerMessageRef }">
                <template v-for="message in messages" :key="message.id">
                  <ChatMessageActions
                    v-if="message.parts.length"
                    :message="message"
                    :register-message-ref="registerMessageRef"
                    :hidden="editingId===message.id || message.id===streamingId"
                    :editable="message.id===lastUserId&&!locked"
                    :can-regenerate="message.id===lastAssistantId && commandContext.canRegenerate"
                    :versions="message.id===lastAssistantId && !locked ? chat?.versions.value : undefined"
                    @restore="chat?.restoreReply($event)"
                    @edit="editingId=message.id"
                    @regenerate="regenerate"
                  >
                    <ChatMessageEditor
                      v-if="editingId===message.id"
                      :text="editText(message)"
                      :disabled="!chat?.canSend.value"
                      @cancel="cancelEdit"
                      @save="saveEdit(message,$event)"
                    />
                    <ChatMessageContent
                      v-else
                      :message="message"
                      :streaming="message.id === streamingId"
                      :reviewing="message.id===streamingId && reviews.length>0"
                    />
                  </ChatMessageActions>
                </template>
              </template>
            </UChatMessages>
            <p
              v-if="!reviews.length && motion==='reduce' && status==='submitted' && messages.at(-1)?.role==='user'"
              role="status"
              class="text-sm text-muted"
            >
              Thinking…
            </p>
          </div>
        </Transition>

        <section
          v-if="reviews.length"
          aria-label="Review project changes"
          class="mt-3 space-y-2 pb-2"
        >
          <p role="status" class="text-sm font-medium text-highlighted">
            Waiting for your review
          </p>
          <ProjectReview
            v-for="change in reviews"
            :key="change.revision"
            :change="change"
            :busy="projectBusy"
            @decide="resolve(change.revision,$event)"
          />
        </section>
        <UAlert
          v-if="chat?.versionsError.value"
          class="mt-4"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          title="Could not load reply versions"
          :description="chat.versionsError.value"
          :actions="[{label: 'Try again', onClick: chat.reloadVersions}]"
        />
        <UAlert
          v-if="error"
          class="mt-4"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          close
          :title="errorTitle"
          :description="errorMessage"
          :actions="[
            notConfigured
              ? { label: 'Open settings', color: 'neutral', variant: 'outline', onClick: openProviderSettings }
              : { label: 'Retry', color: 'neutral', variant: 'outline', icon: 'i-lucide-refresh-cw', disabled: !chat?.canSend.value, onClick: retry },
          ]"
          @update:open="clearError()"
        />
      </div>
    </div>

    <div
      ref="dockEl"
      class="chat-dock pointer-events-none absolute inset-x-0 bottom-0 px-4 pb-5 sm:px-6"
      :class="ready ? 'opacity-100' : 'opacity-0'"
      :data-animate="animate"
      :style="dockStyle"
    >
      <div
        class="chat-dock-fade absolute inset-x-0 bottom-0 -top-10 -z-10 bg-linear-to-t from-default via-default/75 to-transparent"
        :class="started ? 'opacity-100' : 'opacity-0'"
        aria-hidden="true"
      />
      <div class="relative mx-auto w-full max-w-3xl">
        <Transition name="chat-hero">
          <div
            v-if="showHero"
            ref="heroEl"
            class="pointer-events-auto absolute inset-x-0 bottom-full"
            :class="{invisible:!heroFits}"
          >
            <ChatEmptyState
              :choose-model="!model?.model"
              @choose="modelPickerOpen=true"
            />
          </div>
        </Transition>

        <ChatComposer
          ref="promptRef"
          v-model="input"
          v-model:model-open="modelPickerOpen"
          :context-key="contextKey"
          :conversation-id="id"
          :ready="loaded"
          :starting="starting"
          :locked="locked || projectBusy"
          :has-model="hasModel"
          :empty="showHero"
          :autofocus-prompt="!!props.draftId"
          :status="status"
          :command-context="commandContext"
          :execute="executeCommand"
          @submit="onSubmit"
          @stop="stop"
          @retry="retry"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.chat-dock {
  transition: opacity var(--motion-normal) var(--ease-soft);
}
.chat-dock[data-animate="true"] {
  transition:
    opacity var(--motion-normal) var(--ease-soft),
    translate var(--motion-dock) var(--ease-soft);
}
.chat-dock-fade {
  transition: opacity var(--motion-layout) var(--ease-soft);
}
.chat-hero-enter-active,
.chat-hero-leave-active {
  transition:
    opacity var(--motion-normal) var(--ease-soft),
    transform var(--motion-normal) var(--ease-soft);
}
.chat-hero-enter-from,
.chat-hero-leave-to {
  opacity: 0;
  transform: translateY(-8px);
}
.chat-messages-enter-active {
  transition: opacity var(--motion-normal) var(--ease-soft) var(--motion-fast);
}
.chat-messages-enter-from {
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .chat-dock,
  .chat-dock[data-animate="true"],
  .chat-dock-fade,
  .chat-hint,
  .chat-hero-enter-active,
  .chat-hero-leave-active,
  .chat-messages-enter-active {
    transition: none;
  }
}
</style>
