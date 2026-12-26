<script setup lang="ts">
import {
  useElementSize,
  useEventListener,
  usePreferredReducedMotion,
} from "@vueuse/core";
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
import { useMessageJump } from "../composables/useMessageJump";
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
import ModelPicker from "./ModelPicker.vue";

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
const recovery = computed(() => chat.value?.failedAttempt.value);
const unsaved = computed(() => !!chat.value?.unsaved.value);
const needsDecision = computed(() => !!chat.value?.needsDecision.value);
const settling = computed(() =>
  chat.value?.stopping.value
    ? "Stopping…"
    : chat.value?.reconciling.value
      ? "Checking saved reply…"
      : "",
);
function clearError() {
  chat.value?.clearError();
  if (!messages.value.length) hasStarted.value = false;
}
function regenerate() {
  if (commandContext.value.canRegenerate) void chat.value?.regenerate();
}
function retry() {
  if (canRetry.value) void chat.value?.retry();
}
const load = () => chat.value?.load();

const input = ref(drafts.get(draftKey));
watch(input, (value) => drafts.set(draftKey, value), { flush: "sync" });

const hasStarted = ref(false);
// An open chat with messages has no centred layout to settle first.
const ready = ref(loaded.value && messages.value.length > 0);
const animate = ref(ready.value);
const editingId = ref<string | null>(null);
const editor = useTemplateRef<{ focus: () => void }[]>("editor");
const editKey = () => `edit:${contextKey.value}`;
const editDraft = shallowRef("");
function rememberEdit(text: string) {
  editDraft.value = text;
  drafts.set(editKey(), `${editingId.value}\n${text}`);
}
function canEdit(message: UIMessage) {
  return !projectBusy.value && !!chat.value?.canResend(message);
}
const canRetry = computed(
  () => !editingId.value && !!recovery.value && canEdit(recovery.value),
);
function beginEdit(message: UIMessage | undefined) {
  if (!message || editingId.value || !canEdit(message)) return;
  editingId.value = message.id;
  rememberEdit(
    textOf(recovery.value?.id === message.id ? recovery.value : message),
  );
}
watch(
  loaded,
  (isLoaded) => {
    if (!isLoaded || !id.value) return;
    const saved = drafts.get(editKey());
    if (!saved) return;
    const user = lastWithRole(messages.value, "user");
    if (user && saved.startsWith(`${user.id}\n`)) {
      editingId.value = user.id;
      editDraft.value = saved.slice(user.id.length + 1);
    }
  },
  { immediate: true },
);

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
const initialJump = useMessageJump(id, ready, scrollEl, dockHeight);
// Both reviews and recovery actions live after the transcript, outside the
// area UChatMessages scrolls. Wait for the dock's bottom padding to land.
const pendingAction = computed(
  () =>
    reviews.value.at(-1)?.revision ??
    (!settling.value && !editingId.value ? recovery.value?.id : undefined),
);
watch(
  [pendingAction, dockHeight, ready],
  ([action, , mounted]) => {
    const viewport = scrollEl.value;
    if (action && mounted && viewport)
      viewport.scrollTop = viewport.scrollHeight;
  },
  { flush: "post" },
);
// Removing a proposal shrinks the transcript before the SDK renders the
// decision. Keep following it through the final render unless the user scrolls up.
let followingReview = false;
// A scroll event alone is ambiguous: removing the review also clamps scrollTop.
useEventListener(
  scrollEl,
  "wheel",
  (event) => {
    if (event.deltaY < 0) followingReview = false;
  },
  { passive: true },
);
useEventListener(
  scrollEl,
  "touchstart",
  () => {
    followingReview = false;
  },
  { passive: true },
);
useEventListener(scrollEl, "keydown", (event) => {
  if (["PageUp", "ArrowUp", "Home"].includes(event.key))
    followingReview = false;
});
watch(
  () => reviews.value.length,
  (count, previous) => {
    const el = scrollEl.value;
    if (!count && previous && el) {
      followingReview = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    }
  },
  { flush: "sync" },
);
watch(
  [() => messages.value.at(-1)?.id, locked],
  ([, active], _, cleanup) => {
    if (!followingReview) return;
    const frame = requestAnimationFrame(() => {
      const el = scrollEl.value;
      if (el && followingReview) el.scrollTop = el.scrollHeight;
      if (!active) followingReview = false;
    });
    cleanup(() => cancelAnimationFrame(frame));
  },
  { flush: "post" },
);

const { height: heroHeight } = useElementSize(heroEl, undefined, {
  box: "border-box",
});

watch(
  loadError,
  (failure) => {
    if (failure && scrollEl.value) scrollEl.value.scrollTop = 0;
  },
  { flush: "post" },
);

const started = computed(() => hasStarted.value || messages.value.length > 0);
const showHero = computed(() => loaded.value && !started.value);

const heroFits = computed(
  () => rootHeight.value >= dockHeight.value + heroHeight.value + 8,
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
  busy.value && !settling.value ? messages.value.at(-1)?.id : undefined,
);
const lastAssistantId = computed(() => {
  const last = messages.value.at(-1);
  return last?.role === "assistant" && last.parts.length ? last.id : undefined;
});
const allowReplace = computed(
  () =>
    loaded.value &&
    !editingId.value &&
    !projectBusy.value &&
    !needsDecision.value &&
    !locked.value,
);
const canRegenerate = computed(() => {
  if (!allowReplace.value || !lastAssistantId.value) return false;
  const user = lastWithRole(messages.value, "user");
  return !!user && canEdit(user) && !!textOf(user).trim();
});

const modelPickerOpen = ref(false);
const commandContext = computed(() => ({
  isDraft: !props.conversationId,
  pinned: conversations.value.find((c) => c.id === id.value)?.pinned ?? false,
  canRegenerate: canRegenerate.value,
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
    if (editingId.value) focusPrompt();
    else if (scrollEl.value && pendingAction.value)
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
  if (editingId.value) editor.value?.[0]?.focus();
  else promptRef.value?.focus(cursorAtEnd);
}

watch(promptFocus, () => focusPrompt(true));

function onSubmit() {
  if (
    editingId.value ||
    projectBusy.value ||
    needsDecision.value ||
    locked.value
  )
    return;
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
  drafts.forget(editKey());
  editDraft.value = "";
  editingId.value = null;
  // The editor unmounts; keep keyboard focus in the chat.
  nextTick(() => focusPrompt());
}

function saveEdit(message: UIMessage, text: string) {
  if (
    editingId.value === message.id &&
    canEdit(message) &&
    chat.value?.resend(message, text)
  )
    cancelEdit();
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
      class="absolute inset-0 overflow-y-auto scroll-pb-[calc(var(--prompt-h)+1rem)] px-4 pb-[calc(var(--prompt-h)+1rem)] pt-6 sm:px-6"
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
              :status="reviews.length || settling ?'ready':motion==='reduce' && status==='submitted'?'streaming':status"
              :should-scroll-to-bottom="savedScroll===undefined && !pendingAction && !initialJump"
              :should-auto-scroll="!pendingAction"
            >
              <template #viewport="{ onClick }">
                <!-- Keep the control outside the scrolling content. -->
                <Teleport
                  v-if="rootEl && !editingId && !pendingAction"
                  :to="rootEl"
                >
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
                    :editable="!editingId && canEdit(message)"
                    :can-regenerate="message.id===lastAssistantId && commandContext.canRegenerate"
                    :versions="message.id===lastAssistantId && allowReplace ? chat?.versions.value : undefined"
                    @restore="allowReplace && chat?.restoreReply($event)"
                    @edit="beginEdit(message)"
                    @regenerate="regenerate"
                  >
                    <ChatMessageEditor
                      v-if="editingId===message.id"
                      ref="editor"
                      :text="editDraft"
                      :disabled="!canEdit(message)"
                      @change="rememberEdit"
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
              v-if="!settling && !reviews.length && motion==='reduce' && status==='submitted' && messages.at(-1)?.role==='user'"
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
          v-if="loaded && !settling && (error || recovery)"
          class="mt-4"
          :color="error ? 'error' : 'neutral'"
          variant="subtle"
          :icon="error ? 'i-lucide-circle-alert' : 'i-lucide-square'"
          :title="error ? errorTitle : 'Reply stopped'"
        >
          <template #description>
            <p v-if="errorMessage" class="break-words select-text">
              {{ errorMessage }}
            </p>
            <template v-if="unsaved && recovery">
              <p class="mt-1 font-medium">
                {{
                  chat?.provisional.value ? 'Question not saved' : 'Edit not saved'
                }}
              </p>
              <p
                v-if="!chat?.provisional.value"
                class="max-h-32 overflow-auto break-words whitespace-pre-wrap select-text"
              >
                {{ textOf(recovery) }}
              </p>
            </template>
            <details v-if="chat?.failedPartial.value" class="mt-2 text-default">
              <summary>Partial reply · not saved</summary>
              <div
                class="mt-1 max-h-52 overflow-auto break-words whitespace-pre-wrap select-text"
              >
                {{ chat.failedPartial.value }}
              </div>
            </details>
          </template>
          <template #actions>
            <div class="flex flex-wrap items-center gap-2">
              <UButton
                v-if="notConfigured"
                size="sm"
                color="neutral"
                variant="outline"
                label="Open settings"
                @click="openProviderSettings"
              />
              <UButton
                v-if="recovery"
                size="sm"
                color="neutral"
                variant="outline"
                icon="i-lucide-refresh-cw"
                label="Retry"
                :disabled="!canRetry"
                @click="retry"
              />
              <UButton
                v-if="recovery"
                size="sm"
                color="neutral"
                variant="ghost"
                label="Edit question"
                :disabled="!canRetry"
                @click="beginEdit(recovery)"
              />
              <UButton
                size="sm"
                color="neutral"
                variant="ghost"
                :disabled="!!editingId || locked"
                :label="needsDecision ? 'Discard attempt' : 'Dismiss'"
                @click="clearError"
              />
            </div>
          </template>
        </UAlert>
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
              :available-height="rootHeight - dockHeight"
              :choose-model="!model?.model"
              @choose="modelPickerOpen=true"
              @connect="connect(id ?? undefined)"
            />
          </div>
        </Transition>

        <div
          v-if="editingId"
          class="pointer-events-auto flex items-center justify-center gap-2"
        >
          <ModelPicker v-if="!hasModel" :conversation-id="id ?? undefined" />
          <UButton
            color="neutral"
            variant="outline"
            label="Return to edit"
            icon="i-lucide-pencil"
            @click="focusPrompt()"
          />
        </div>
        <div v-show="!editingId">
          <ChatComposer
            ref="promptRef"
            v-model="input"
            v-model:model-open="modelPickerOpen"
            :context-key="contextKey"
            :conversation-id="id"
            :ready="loaded && !editingId"
            :starting="starting"
            :locked="locked || projectBusy || !!editingId"
            :has-model="hasModel"
            :hide-connect="showHero && heroFits"
            :settling="settling"
            :unsaved="needsDecision && !!recovery && loaded"
            :can-retry="canRetry"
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
