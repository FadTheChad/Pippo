<script setup lang="ts">
import { Markdown } from "@comark/vue";

// -- SHIKI --
import shiki from "@comark/vue/plugins/shiki";
import c from "@shikijs/langs/c";
import cpp from "@shikijs/langs/cpp";
import css from "@shikijs/langs/css";
import diff from "@shikijs/langs/diff";
import dockerfile from "@shikijs/langs/dockerfile";
import go from "@shikijs/langs/go";
import graphql from "@shikijs/langs/graphql";
import html from "@shikijs/langs/html";
import java from "@shikijs/langs/java";
import kotlin from "@shikijs/langs/kotlin";
import php from "@shikijs/langs/php";
import python from "@shikijs/langs/python";
import ruby from "@shikijs/langs/ruby";
import rust from "@shikijs/langs/rust";
import sql from "@shikijs/langs/sql";
import swift from "@shikijs/langs/swift";
import toml from "@shikijs/langs/toml";
import xml from "@shikijs/langs/xml";
// -- SHIKI --

import { Channel } from "@tauri-apps/api/core";
import { type ChatStatus, isTextUIPart, type UIMessage } from "ai";
import { computed, ref } from "vue";
import { commands, type StreamEvent } from "../bindings";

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
const pending = ref(false);

const status = computed<ChatStatus>(() =>
  pending.value ? "submitted" : streamingId.value ? "streaming" : "ready",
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

  pending.value = true;
  const channel = new Channel<StreamEvent>();

  channel.onmessage = (chunk) => {
    if (pending.value) pending.value = false;

    switch (chunk.event) {
      case "textDelta":
        part.text += chunk.text;
        break;
    }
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
                    :plugins="[shiki({ languages: [html, css, python, sql, go, rust, java, c, cpp, ruby, php, swift, kotlin, diff, dockerfile, xml, toml, graphql]})]"
                    class="*:first:mt-0 *:last:mb-0"
                    caret
                  />
                  <template #fallback>
                    <div class="flex flex-col gap-2 w-full">
                      <USkeleton class="h-4 w-3/4" />
                      <USkeleton class="h-4 w-1/2" />
                      <USkeleton class="h-4 w-5/6" />
                    </div>
                  </template>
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
