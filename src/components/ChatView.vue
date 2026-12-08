<script setup lang="ts">
import {
  useElementSize,
  useFocusWithin,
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
  useId,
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
import { useDrafts } from "../composables/useDrafts";
import { useLibrary } from "../composables/useLibrary";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { useTabs } from "../composables/useTabs";
import {
  COMMANDS,
  type CommandId,
  matchCommands,
  parseSlash,
} from "../lib/commands";
import { lastWithRole, textOf } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { ChatError, errorText } from "../transport";
import ChatEmptyState from "./ChatEmptyState.vue";
import ChatMessageContent from "./ChatMessageContent.vue";
import ModelPicker from "./ModelPicker.vue";
import SlashCommandMenu from "./SlashCommandMenu.vue";

// A draft (`draftId`, no `conversationId`) has no chat until its first send.
const props = defineProps<{ conversationId?: string; draftId?: string }>();

const id = ref(props.conversationId ?? null);
const draftKey = props.conversationId ?? `new:${props.draftId}`;
const { openProviderSettings, openSettings, settingsSection } = useSettings();
const { usable: hasModel } = useChatModel(id);
const {
  conversations,
  create,
  createConversation,
  remove,
  togglePin,
  exportMarkdown,
} = useConversations();
const { renameRequest } = useConversationMenu();
const { start: connect } = useConnectWizard();
const { providers } = useProviders();
const { pickAndImport } = useLibrary();
const { promptFocus, promoteDraft, openLibrary } = useTabs();
const drafts = useDrafts();
const reducedMotion = usePreferredReducedMotion();

// Retained, never stopped here: replies keep streaming after the view goes.
const sessions = useChatSessions();
const chat = shallowRef<ChatSession | null>(null);
function attach(conversationId: string) {
  sessions.retain(conversationId);
  chat.value = sessions.session(conversationId);
}
if (id.value) attach(id.value);

const starting = ref(false);
const messages = computed(() => chat.value?.messages.value ?? []);
const status = computed(
  () => chat.value?.status.value ?? (starting.value ? "submitted" : "ready"),
);
const error = computed(() => chat.value?.error.value);
const loaded = computed(() => chat.value?.loaded.value ?? true);
const loadError = computed(() => chat.value?.loadError.value ?? "");
const busy = computed(() => chat.value?.busy.value ?? false);
const locked = computed(() => chat.value?.locked.value ?? starting.value);
const rewinding = computed(() => chat.value?.rewinding.value ?? false);
const stop = () => chat.value?.stop();
const clearError = () => chat.value?.clearError();
const regenerate = () => chat.value?.regenerate();
const load = () => chat.value?.load();

const input = ref(drafts.get(draftKey));
watch(input, (value) => drafts.set(draftKey, value));

const hasStarted = ref(false);
// An open chat with messages has no centred layout to settle first.
const ready = ref(loaded.value && messages.value.length > 0);
const animate = ref(ready.value);
const copiedId = ref<string | null>(null);
const editingId = ref<string | null>(null);
const editText = ref("");

const rootEl = useTemplateRef<HTMLElement>("rootEl");
const dockEl = useTemplateRef<HTMLElement>("dockEl");
const heroEl = useTemplateRef<HTMLElement>("heroEl");
const editRef = useTemplateRef<{
  textareaRef?: HTMLTextAreaElement | null;
}>("editRef");
const promptRef = useTemplateRef<{
  textareaRef?: HTMLTextAreaElement | null;
}>("promptRef");

const { height: rootHeight } = useElementSize(rootEl);
const { height: dockHeight } = useElementSize(dockEl, undefined, {
  box: "border-box",
});
const { height: heroHeight } = useElementSize(heroEl, undefined, {
  box: "border-box",
});
const { focused: dockFocused } = useFocusWithin(dockEl);

const started = computed(() => hasStarted.value || messages.value.length > 0);
const showHero = computed(() => loaded.value && !started.value);

const emptyOffset = computed(() =>
  Math.max(0, (rootHeight.value - dockHeight.value - heroHeight.value) / 2),
);

const dockStyle = computed(() => ({
  translate: started.value ? "0 0" : `0 ${-emptyOffset.value}px`,
}));

const hintVisible = computed(() => dockFocused.value || !!input.value);

const streamingId = computed(() =>
  busy.value ? messages.value.at(-1)?.id : undefined,
);
const lastAssistantId = computed(
  () => lastWithRole(messages.value, "assistant", true)?.id,
);
const lastUserId = computed(() => lastWithRole(messages.value, "user")?.id);

const listId = `chat-commands-${useId()}`;
const promptFocused = ref(false);
const activeCommand = ref(0);
const modelPickerOpen = ref(false);
const query = computed(() => parseSlash(input.value));
const commandContext = computed(() => ({
  isDraft: !props.conversationId,
  pinned: conversations.value.find((c) => c.id === id.value)?.pinned ?? false,
  canRegenerate: !!chat.value && !locked.value && !!lastAssistantId.value,
}));
const matches = computed(() =>
  query.value === null ? [] : matchCommands(query.value, commandContext.value),
);
// Escape keeps both the draft and textarea focus. A new edit or focus reopens it.
const dismissed = ref(false);
const menuOpen = computed({
  get: () =>
    promptFocused.value && !dismissed.value && matches.value.length > 0,
  set: (open: boolean) => {
    dismissed.value = !open;
  },
});
watch([input, promptFocused], () => {
  dismissed.value = false;
});
watch(matches, () => {
  activeCommand.value = 0;
});

async function selectCommand(command: CommandId) {
  if (!menuOpen.value || !matches.value.some((item) => item.id === command))
    return;
  input.value = "";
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

function onCommandKey(event: KeyboardEvent) {
  if (
    !menuOpen.value ||
    event.isComposing ||
    event.keyCode === 229 ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    event.shiftKey
  )
    return;
  const count = matches.value.length;
  switch (event.key) {
    case "ArrowDown":
      activeCommand.value = (activeCommand.value + 1) % count;
      break;
    case "ArrowUp":
      activeCommand.value = (activeCommand.value + count - 1) % count;
      break;
    case "Enter": {
      const item = matches.value[activeCommand.value];
      if (item) void selectCommand(item.id);
      break;
    }
    case "Escape":
      menuOpen.value = false;
      break;
    default:
      return;
  }
  event.preventDefault();
  event.stopPropagation();
}

const notConfigured = computed(
  () =>
    error.value instanceof ChatError && error.value.kind === "notConfigured",
);

const errorMessage = computed(() =>
  error.value ? errorText(error.value) : "",
);

onMounted(async () => {
  await load();
  await nextTick();
  requestAnimationFrame(() => {
    ready.value = true;
    requestAnimationFrame(() => {
      animate.value = true;
    });
  });
});

function focusPrompt(cursorAtEnd = false) {
  const el = promptRef.value?.textareaRef;
  if (!el) return;
  el.focus();
  if (cursorAtEnd) el.setSelectionRange(el.value.length, el.value.length);
}

watch(promptFocus, () => focusPrompt(true));

function onSubmit() {
  if (menuOpen.value && COMMANDS.some((cmd) => cmd.id === query.value)) return;
  if (!chat.value) {
    void startChat();
    return;
  }
  if (!chat.value.submit(input.value)) return;
  input.value = "";
  hasStarted.value = true;
}

/**
 * A draft's first send creates the chat. This view shows it right away;
 * the tab becomes the chat once the layout has settled, so the page swap
 * that follows changes nothing on screen.
 */
async function startChat() {
  const text = input.value.trim();
  const tabId = props.draftId;
  if (!text || !tabId || starting.value || !hasModel.value) return;
  starting.value = true;
  try {
    const created = await createConversation();
    if (!created) return;
    // Held from here on, as `attach` would; released on unmount.
    sessions.retain(created.id);
    if (!(await sessions.send(created.id, text))) {
      sessions.release(created.id);
      await remove(created.id);
      return;
    }
    input.value = "";
    drafts.set(draftKey, "");
    if (disposed) sessions.release(created.id);
    else {
      id.value = created.id;
      chat.value = sessions.session(created.id);
      hasStarted.value = true;
    }
    // Not cleared on unmount: the tab must become the chat regardless.
    setTimeout(
      () => void promoteDraft(tabId, created.id),
      reducedMotion.value === "reduce" ? 0 : 450,
    );
  } finally {
    starting.value = false;
  }
}

function startEdit(message: UIMessage) {
  if (locked.value) return;
  editingId.value = message.id;
  editText.value = textOf(message);
  nextTick(() => editRef.value?.textareaRef?.focus());
}

function cancelEdit() {
  editingId.value = null;
  // The editor unmounts; keep keyboard focus in the chat.
  nextTick(() => focusPrompt());
}

async function saveEdit(message: UIMessage) {
  const text = editText.value.trim();
  if (!text) return;
  cancelEdit();
  await chat.value?.resend(message, text);
}

function onEditKeydown(event: KeyboardEvent, message: UIMessage) {
  if (event.isComposing) return;
  if (event.key === "Escape") {
    cancelEdit();
  } else if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    saveEdit(message);
  }
}

let copyTimer: ReturnType<typeof setTimeout> | undefined;

async function copy(message: UIMessage) {
  try {
    await navigator.clipboard.writeText(textOf(message));
  } catch (e) {
    notifyError("Could not copy", e);
    return;
  }
  copiedId.value = message.id;
  clearTimeout(copyTimer);
  copyTimer = setTimeout(() => {
    copiedId.value = null;
  }, 1500);
}

let disposed = false;
onScopeDispose(() => {
  disposed = true;
  clearTimeout(copyTimer);
  if (id.value) sessions.release(id.value);
});

onBeforeUnmount(() => drafts.set(draftKey, input.value));
</script>

<template>
  <div
    ref="rootEl"
    class="relative h-full min-h-0 overflow-hidden bg-default"
    :style="{ '--prompt-h': `${dockHeight}px` }"
  >
    <div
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
              :status="status"
              should-auto-scroll
              :user="{
                side: 'right',
                variant: 'soft',
                ui: {
                  body: 'min-w-16',
                  content: 'min-h-10 rounded-2xl px-4 py-2.5',
                  actions: 'group-focus-within/message:opacity-100',
                },
              }"
              :assistant="{
                variant: 'naked',
                ui: { actions: 'group-focus-within/message:opacity-100' },
              }"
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
                    @click="onClick"
                  />
                </Teleport>
              </template>

              <template #indicator>
                <UChatShimmer text="Thinking…" class="text-sm" />
              </template>

              <template #content="{ message }">
                <div
                  v-if="editingId === message.id"
                  class="flex w-[28rem] max-w-full flex-col gap-2"
                >
                  <UTextarea
                    v-model="editText"
                    ref="editRef"
                    autoresize
                    :rows="2"
                    :maxrows="10"
                    variant="none"
                    class="w-full"
                    aria-label="Edit message"
                    @keydown="onEditKeydown($event, message)"
                  />
                  <div class="flex justify-end gap-2">
                    <UButton
                      label="Cancel"
                      color="neutral"
                      variant="ghost"
                      size="xs"
                      @click="cancelEdit"
                    />
                    <UButton
                      label="Save & resend"
                      size="xs"
                      :disabled="!editText.trim()"
                      @click="saveEdit(message)"
                    />
                  </div>
                </div>
                <ChatMessageContent
                  v-else
                  :message="message"
                  :streaming="message.id === streamingId"
                />
              </template>

              <template #actions="{ message }">
                <div
                  v-if="message.id !== streamingId && editingId !== message.id"
                  class="flex items-center gap-0.5"
                >
                  <UButton
                    :icon="copiedId === message.id ? 'i-lucide-check' : 'i-lucide-copy'"
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    aria-label="Copy message"
                    @click="copy(message)"
                  />
                  <UButton
                    v-if="message.id === lastUserId && !locked"
                    icon="i-lucide-pencil"
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    aria-label="Edit and resend"
                    @click="startEdit(message)"
                  />
                  <UButton
                    v-if="message.id === lastAssistantId && !locked"
                    icon="i-lucide-refresh-cw"
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    aria-label="Regenerate response"
                    @click="regenerate"
                  />
                </div>
              </template>
            </UChatMessages>
          </div>
        </Transition>

        <UAlert
          v-if="error"
          class="mt-4"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          close
          :title="notConfigured ? 'AI provider not configured' : 'Something went wrong'"
          :description="errorMessage"
          :actions="[
            notConfigured
              ? { label: 'Open settings', color: 'neutral', variant: 'outline', onClick: openProviderSettings }
              : { label: 'Retry', color: 'neutral', variant: 'outline', icon: 'i-lucide-refresh-cw', onClick: regenerate },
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
          >
            <ChatEmptyState />
          </div>
        </Transition>

        <UPopover
          v-model:open="menuOpen"
          :modal="false"
          :dismissible="false"
          :content="{ side: 'top', align: 'start', sideOffset: 6, onOpenAutoFocus: e => e.preventDefault(), onCloseAutoFocus: e => e.preventDefault() }"
          :ui="{ content: 'w-96 max-w-[calc(100vw-2rem)]' }"
        >
          <template #anchor>
            <!-- biome-ignore lint/a11y/noStaticElementInteractions: Captures the focused textarea's keys before ChatPrompt handles them; this wrapper is not a control. -->
            <div @keydown.capture="onCommandKey">
              <UChatPrompt
                ref="promptRef"
                v-model="input"
                :status="status"
                :disabled="!loaded"
                variant="naked"
                :rows="1"
                :maxrows="8"
                placeholder="Message Pippo…"
                aria-autocomplete="list"
                :aria-controls="menuOpen ? listId : undefined"
                :aria-activedescendant="menuOpen ? `${listId}-${activeCommand}` : undefined"
                @focus="promptFocused = true"
                @blur="promptFocused = false"
                class="prompt-surface"
                :ui="{
            body: 'items-center gap-2 px-1',
            base: 'px-2 py-1.5 text-base/6',
            footer: 'flex items-center justify-between gap-2 px-1 pt-1',
          }"
                @submit="onSubmit"
              >
                <template #footer>
                  <ModelPicker
                    v-model:open="modelPickerOpen"
                    :conversation-id="id ?? undefined"
                  />
                  <UChatPromptSubmit
                    :status="status"
                    :disabled="!loaded || rewinding || !input.trim() || !hasModel"
                    class="rounded-xl"
                    @stop="stop"
                    @reload="regenerate"
                  />
                </template>
              </UChatPrompt>
            </div>
          </template>
          <template #content>
            <SlashCommandMenu
              :items="matches"
              :active="activeCommand"
              :list-id="listId"
              @hover="activeCommand = $event"
              @select="selectCommand"
            />
          </template>
        </UPopover>

        <p
          class="chat-hint mt-2 flex h-4 items-center justify-center gap-1.5 text-[11px] text-dimmed"
          :class="hintVisible ? 'opacity-100' : 'opacity-0'"
          aria-hidden="true"
        >
          <UKbd value="enter" size="sm" />
          <span>to send</span>
          <span class="mx-1">·</span>
          <UKbd value="shift" size="sm" />
          <UKbd value="enter" size="sm" />
          <span>for a new line</span>
        </p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.chat-dock {
  transition: opacity 200ms ease;
}
.chat-dock[data-animate="true"] {
  transition:
    opacity 200ms ease,
    translate 450ms cubic-bezier(0.22, 1, 0.36, 1);
}
.chat-dock-fade,
.chat-hint {
  transition: opacity 250ms ease;
}
.chat-hero-enter-active,
.chat-hero-leave-active {
  transition:
    opacity 250ms ease,
    transform 250ms ease;
}
.chat-hero-enter-from,
.chat-hero-leave-to {
  opacity: 0;
  transform: translateY(-8px);
}
.chat-messages-enter-active {
  transition: opacity 300ms ease 150ms;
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
