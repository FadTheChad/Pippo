<script setup lang="ts">
import { useChat } from "@ai-sdk/vue";
import { useElementSize, useFocusWithin } from "@vueuse/core";
import type { UIMessage } from "ai";
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  onScopeDispose,
  ref,
  useTemplateRef,
  watch,
} from "vue";
import { commands } from "../bindings";
import { useChatModel } from "../composables/useChatModel";
import { useConversations } from "../composables/useConversations";
import { useDrafts } from "../composables/useDrafts";
import { useSettings } from "../composables/useSettings";
import { lastWithRole, textOf, toUiMessage } from "../lib/messages";
import { notifyError } from "../lib/notify";
import { ChatError, errorText, TauriChatTransport } from "../transport";
import ChatEmptyState from "./ChatEmptyState.vue";
import ChatMessageContent from "./ChatMessageContent.vue";
import ModelPicker from "./ModelPicker.vue";

const props = defineProps<{ conversationId: string }>();

const id = props.conversationId;
const { applyTitle, touch } = useConversations();
const { openProviderSettings: openSettings } = useSettings();
const { model, usable: hasModel, remember: rememberModel } = useChatModel(id);
const drafts = useDrafts();

const input = ref(drafts.get(id));
watch(input, (value) => drafts.set(id, value));

const loaded = ref(false);
const loadError = ref("");
const hasStarted = ref(false);
const ready = ref(false);
const animate = ref(false);
const copiedId = ref<string | null>(null);
const editingId = ref<string | null>(null);
const editText = ref("");

const { messages, sendMessage, status, error, stop, clearError } = useChat({
  generateId: () => crypto.randomUUID(),
  throttle: 50,
  transport: new TauriChatTransport(
    () => id,
    () => model.value,
    (title) => applyTitle(id, title),
  ),
  onFinish: () => touch(id),
});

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

const busy = computed(
  () => status.value === "submitted" || status.value === "streaming",
);
const rewinding = ref(false);
const locked = computed(() => busy.value || rewinding.value);

const streamingId = computed(() =>
  busy.value ? messages.value.at(-1)?.id : undefined,
);
const lastAssistantId = computed(
  () => lastWithRole(messages.value, "assistant", true)?.id,
);
const lastUserId = computed(() => lastWithRole(messages.value, "user")?.id);

const notConfigured = computed(
  () =>
    error.value instanceof ChatError && error.value.kind === "notConfigured",
);

const errorMessage = computed(() =>
  error.value ? errorText(error.value) : "",
);

async function loadMessages() {
  loadError.value = "";
  try {
    const result = await commands.getMessages(id);
    if (result.status === "error") throw result.error;
    messages.value = result.data.map(toUiMessage);
    loaded.value = true;
  } catch (error) {
    loadError.value = errorText(error);
  }
}

onMounted(async () => {
  await loadMessages();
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

function prefill(text: string) {
  input.value = text;
  nextTick(() => focusPrompt(true));
}

async function onSubmit() {
  const text = input.value.trim();
  if (!loaded.value || !text || locked.value || !model.value?.model) return;
  input.value = "";
  hasStarted.value = true;
  if (error.value) clearError();
  // The backend stores the model it is sent with; mirror that locally.
  rememberModel(model.value);
  await sendMessage({ text });
}

async function resend(user: UIMessage, text: string) {
  if (locked.value || !model.value?.model) return;
  rememberModel(model.value);
  // Status stays "ready" while the backend rewinds, so lock sends meanwhile.
  rewinding.value = true;
  try {
    const removed = await commands.deleteMessagesFrom(id, user.id);
    if (removed.status === "error" && removed.error.kind !== "notFound") {
      notifyError("Could not rewind the conversation", removed.error);
      return;
    }
    if (error.value) clearError();
    await sendMessage({ text, messageId: user.id });
  } catch (e) {
    notifyError("Could not resend the message", e);
  } finally {
    rewinding.value = false;
  }
}

async function regenerate() {
  const user = lastWithRole(messages.value, "user");
  if (user) await resend(user, textOf(user));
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
  await resend(message, text);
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

onScopeDispose(() => clearTimeout(copyTimer));

onBeforeUnmount(() => {
  if (busy.value) void stop();
  drafts.set(id, input.value);
});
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
          :actions="[{ label: 'Try again', onClick: loadMessages }]"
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
              ? { label: 'Open settings', color: 'neutral', variant: 'outline', onClick: openSettings }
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
            <ChatEmptyState @pick="prefill" />
          </div>
        </Transition>

        <UChatPrompt
          ref="promptRef"
          v-model="input"
          :status="status"
          :disabled="!loaded"
          variant="naked"
          :rows="1"
          :maxrows="8"
          placeholder="Message Pippo…"
          class="acrylic pointer-events-auto rounded-2xl px-3 py-2.5 shadow-xl shadow-black/5 ring ring-default/80 transition-shadow duration-200 focus-within:shadow-2xl has-[textarea:focus-visible]:ring-primary/60 dark:shadow-black/25"
          :ui="{
            body: 'items-center gap-2 px-1',
            base: 'px-2 py-1.5 text-base/6',
            footer: 'flex items-center justify-between gap-2 px-1 pt-1',
          }"
          @submit="onSubmit"
        >
          <template #footer>
            <ModelPicker :conversation-id="id" />
            <UChatPromptSubmit
              :status="status"
              :disabled="!loaded || rewinding || !input.trim() || !hasModel"
              class="rounded-xl"
              @stop="stop"
              @reload="regenerate"
            />
          </template>
        </UChatPrompt>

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
