<script setup lang="ts">
import { Markdown } from "@comark/vue";
import shiki from "@comark/vue/plugins/shiki";
import { Channel } from "@tauri-apps/api/core";
import { type ChatStatus, isTextUIPart, type UIMessage } from "ai";
import { computed, ref } from "vue";
import { commands } from "../bindings";

const input = ref("");

// Seeded with a fake exchange so there's something on screen immediately —
// no backend call needed to see the UI.
const messages = ref<UIMessage[]>([
  {
    id: crypto.randomUUID(),
    role: "user",
    parts: [{ type: "text", text: "Hey, can you show me a quick example?" }],
  },
  {
    id: crypto.randomUUID(),
    role: "assistant",
    parts: [
      {
        type: "text",
        text: [
          "Sure — here's a **mock** message with some markdown:",
          "",
          "- Bullet one",
          "- Bullet two",
          "",
          "```ts",
          "const greet = (name: string) => `Hello, ${name}!`",
          "```",
        ].join("\n"),
      },
    ],
  },
]);

const streamingId = ref<string | null>(null);
const status = computed<ChatStatus>(() =>
  streamingId.value ? "streaming" : "ready",
);

async function onSubmit() {
  const text = input.value.trim();
  if (!text || streamingId.value) return;

  messages.value.push({
    id: crypto.randomUUID(),
    role: "user",
    parts: [{ type: "text", text }],
  });
  input.value = "";

  const assistantId = crypto.randomUUID();

  messages.value.push({
    id: assistantId,
    role: "assistant",
    parts: [{ type: "text", text: "" }],
  });

  streamingId.value = assistantId;

  // Access the reactive proxy instance from messages.value
  const targetMsg = messages.value[messages.value.length - 1];
  const part = targetMsg?.parts[0];

  if (!part || !isTextUIPart(part)) {
    streamingId.value = null;
    return;
  }

  const channel = new Channel<string>();

  channel.onmessage = (chunk) => {
    part.text += chunk;
  };

  try {
    await commands.sendMessage(
      {
        content: text,
        role: "user",
        parts: [],
        tokens: null,
      },
      channel,
    );
  } catch (error) {
    console.error("AI request failed:", error);
  } finally {
    streamingId.value = null;
  }
}
</script>

<template>
  <div class="flex flex-col h-screen">
    <header
      class="shrink-0 flex items-center justify-between gap-2 px-4 h-14 border-b border-default"
    >
      <div class="flex items-center gap-2 font-semibold">
        <UIcon name="i-lucide-bot" class="size-5 text-primary" />
        <span>Pippo Chat</span>
      </div>
      <UColorModeButton />
    </header>
    <div class="flex-1 overflow-y-auto">
      <div
        class="mx-auto flex min-h-full w-full max-w-3xl flex-col gap-4 px-4 py-6"
      >
        <UChatMessages
          :messages="messages"
          :status="status"
          should-auto-scroll
          :ui="{
            viewport: 'top-auto bottom-28',
          }"
        >
          <template #content="{ message }">
            <template
              v-for="(part, index) in message.parts"
              :key="`${message.id}-${part.type}-${index}`"
            >
              <template v-if="isTextUIPart(part)">
                <Suspense v-if="message.role === 'assistant'">
                  <Markdown
                    :value="part.text"
                    :streaming="message.id === streamingId"
                    :plugins="[shiki()]"
                    class="*:first:mt-0 *:last:mb-0"
                    caret
                  />
                </Suspense>
                <p v-else class="whitespace-pre-wrap">
                  {{ part.text }}
                </p>
              </template>
            </template>
          </template>
        </UChatMessages>
        <UChatPrompt v-model="input" class="sticky bottom-6" @submit="onSubmit">
          <UChatPromptSubmit :status="status" />
        </UChatPrompt>
      </div>
    </div>
  </div>
</template>
