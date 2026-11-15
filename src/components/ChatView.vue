<script setup lang="ts">
import { useChat } from "@ai-sdk/vue";
import type { UIMessage } from "ai";
import { computed, onMounted, ref } from "vue";
import { commands, type MessageDto } from "../bindings";
import { useConversations } from "../composables/useConversations";
import { errorText, TauriChatTransport } from "../transport";
import ChatEmptyState from "./ChatEmptyState.vue";
import ChatMessageContent from "./ChatMessageContent.vue";

const props = defineProps<{ conversationId: string }>();
const emit = defineEmits<{ "open-settings": [] }>();

const { applyTitle, touch } = useConversations();
const id = props.conversationId;

const input = ref("");
const loaded = ref(false);
const copiedId = ref<string | null>(null);

function toUiMessage(m: MessageDto): UIMessage {
  const parts: UIMessage["parts"] = [];
  if (m.reasoning) {
    parts.push({ type: "reasoning", text: m.reasoning, state: "done" });
  }
  if (m.toolCalls) {
    try {
      const calls = JSON.parse(m.toolCalls) as {
        id: string;
        name: string;
        arguments: string;
        result?: string;
        isError?: boolean;
      }[];
      for (const c of calls) {
        let input: unknown = c.arguments;
        try {
          input = JSON.parse(c.arguments);
        } catch {
          // keep raw
        }
        parts.push(
          c.isError
            ? {
                type: "dynamic-tool",
                toolCallId: c.id,
                toolName: c.name,
                state: "output-error",
                input,
                errorText: c.result ?? "",
              }
            : {
                type: "dynamic-tool",
                toolCallId: c.id,
                toolName: c.name,
                state: "output-available",
                input,
                output: c.result ?? "",
              },
        );
      }
    } catch {
      // ignore malformed tool calls
    }
  }
  if (m.content) parts.push({ type: "text", text: m.content });
  return {
    id: m.id,
    role: m.role === "user" ? "user" : "assistant",
    parts,
  };
}

async function fetchMessages(): Promise<UIMessage[] | null> {
  const r = await commands.getMessages(id);
  return r.status === "ok" ? r.data.map(toUiMessage) : null;
}

const { messages, sendMessage, status, error, stop, clearError } = useChat({
  // Coalesce token bursts so Markdown and syntax highlighting stay responsive.
  throttle: 50,
  transport: new TauriChatTransport(
    () => id,
    (title) => applyTitle(id, title),
  ),
  onFinish: async () => {
    touch(id);
    await sync();
  },
});

function setMessages(m: UIMessage[]) {
  messages.value = m;
}

async function sync() {
  const m = await fetchMessages();
  if (m && status.value !== "streaming" && status.value !== "submitted") {
    setMessages(m);
  }
}

onMounted(async () => {
  const m = await fetchMessages();
  if (m) setMessages(m);
  loaded.value = true;
  document
    .querySelector<HTMLTextAreaElement>("[data-chat-prompt] textarea")
    ?.focus();
});

const busy = computed(
  () => status.value === "submitted" || status.value === "streaming",
);

const notConfigured = computed(
  () => !!error.value && /notConfigured/i.test(errorText(error.value)),
);

const errorMessage = computed(() => {
  if (!error.value) return "";
  const m = errorText(error.value);
  return /notConfigured/i.test(m) ? "No AI provider is configured yet." : m;
});

async function send(text: string) {
  const t = text.trim();
  if (!t || busy.value) return;
  if (error.value) clearError();
  await sendMessage({ text: t });
}

async function onSubmit() {
  const t = input.value;
  if (!t.trim() || busy.value) return;
  input.value = "";
  await send(t);
}

async function regenerate() {
  if (busy.value) return;
  await sync();
  const list = messages.value;
  let idx = -1;
  for (let i = list.length - 1; i >= 0; i--) {
    if (list[i].role === "user") {
      idx = i;
      break;
    }
  }
  if (idx < 0) return;
  const user = list[idx];
  const text = user.parts
    .map((p) => (p.type === "text" ? p.text : ""))
    .join("");
  await commands.deleteMessagesFrom(id, user.id);
  setMessages(list.slice(0, idx));
  if (error.value) clearError();
  await sendMessage({ text });
}

function textOf(m: UIMessage) {
  return m.parts.map((p) => (p.type === "text" ? p.text : "")).join("");
}

async function copy(m: UIMessage) {
  await navigator.clipboard.writeText(textOf(m));
  copiedId.value = m.id;
  setTimeout(() => {
    if (copiedId.value === m.id) copiedId.value = null;
  }, 1500);
}

const lastAssistantId = computed(
  () => [...messages.value].reverse().find((m) => m.role === "assistant")?.id,
);
</script>

<template>
  <div class="relative h-full min-h-0">
    <div class="h-full overflow-y-auto px-4 sm:px-6">
      <div class="mx-auto flex min-h-full w-full max-w-3xl flex-col pb-44 pt-8">
        <div v-if="!loaded" class="flex flex-col gap-4">
          <USkeleton class="h-4 w-2/3" />
          <USkeleton class="h-4 w-1/2" />
        </div>
        <ChatEmptyState v-else-if="!messages.length" @pick="send" />
        <UChatMessages
          v-else
          :messages="messages"
          :status="status"
          should-auto-scroll
          :spacing-offset="160"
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
          <template #content="{ message }">
            <ChatMessageContent :message="message" />
          </template>
          <template #actions="{ message }">
            <div
              v-if="!(busy && message.id === lastAssistantId)"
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
                v-if="message.id === lastAssistantId"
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

        <div v-if="error" class="mt-4">
          <UAlert
            color="error"
            variant="subtle"
            icon="i-lucide-circle-alert"
            :title="notConfigured ? 'AI provider not configured' : 'Something went wrong'"
            :description="errorMessage"
            :actions="[
              notConfigured
                ? { label: 'Open settings', color: 'neutral', variant: 'outline', onClick: () => emit('open-settings') }
                : { label: 'Retry', color: 'neutral', variant: 'outline', icon: 'i-lucide-refresh-cw', onClick: regenerate },
            ]"
          />
        </div>
      </div>
    </div>

    <div
      class="pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-t from-default via-default/75 to-transparent px-4 pb-5 pt-12 sm:px-6"
    >
      <div
        data-chat-prompt
        class="pointer-events-auto mx-auto w-full max-w-3xl"
      >
        <UChatPrompt
          v-model="input"
          variant="naked"
          :rows="1"
          :maxrows="8"
          placeholder="Message Pippo…"
          class="acrylic rounded-2xl px-3 py-2.5 shadow-xl shadow-black/5 ring ring-default/80 transition-shadow duration-200 focus-within:shadow-2xl has-[textarea:focus-visible]:ring-primary/60 dark:shadow-black/25"
          :ui="{
            body: 'items-center gap-2 px-1',
            base: 'px-2 py-1.5 text-base/6',
          }"
          @submit="onSubmit"
        >
          <UChatPromptSubmit
            :status="status"
            :disabled="!input.trim()"
            class="rounded-xl"
            @stop="stop"
          />
        </UChatPrompt>
        <p class="mt-2 text-center text-[11px] tracking-wide text-dimmed">
          Enter to send · Shift+Enter for a new line
        </p>
      </div>
    </div>
  </div>
</template>
