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

import { isPartStreaming, isToolStreaming } from "@nuxt/ui/utils/ai";

import { Channel } from "@tauri-apps/api/core";
import {
  type ChatStatus,
  type DynamicToolUIPart,
  getToolName,
  isReasoningUIPart,
  isTextUIPart,
  isToolUIPart,
  type ReasoningUIPart,
  type TextUIPart,
  type ToolUIPart,
  type UIDataTypes,
  type UIMessage,
  type UIMessagePart,
  type UITools,
} from "ai";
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
const errorMsg = ref<Error | undefined>();

const status = computed<ChatStatus>(() =>
  pending.value ? "submitted" : streamingId.value ? "streaming" : "ready",
);

type SomeTool = DynamicToolUIPart | ToolUIPart;

function pushPart<T extends UIMessagePart<UIDataTypes, UITools>>(
  parts: UIMessage["parts"],
  part: T,
): T {
  parts.push(part);
  return parts[parts.length - 1] as T;
}

function markDone(part: TextUIPart | ReasoningUIPart | null) {
  if (part) part.state = "done";
}

function toolStatusText(part: SomeTool) {
  const name = getToolName(part);
  if (part.state === "output-error") return `${name} failed`;
  if (part.state === "output-available") return `Ran ${name}`;
  return `Running ${name}`;
}

// biome-ignore lint/correctness/noUnusedVariables: Formatter thinks this is not being used, but it is???
function formatToolPart(part: SomeTool) {
  const sections: string[] = [];
  if (part.input !== undefined) {
    const input =
      typeof part.input === "string"
        ? part.input
        : JSON.stringify(part.input, null, 2);
    sections.push(`Input\n${input}`);
  }
  if (part.state === "output-available") {
    sections.push(`Output\n${part.output}`);
  } else if (part.state === "output-error") {
    sections.push(`Error\n${part.errorText}`);
  }
  return sections.join("\n\n");
}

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
  messages.value.push({ id: assistantId, role: "assistant", parts: [] });

  const assistantMessage = messages.value[messages.value.length - 1];

  streamingId.value = assistantId;
  pending.value = true;
  errorMsg.value = undefined;

  let activeText: TextUIPart | null = null;
  let activeReasoning: ReasoningUIPart | null = null;
  const toolParts = new Map<string, SomeTool>();

  const channel = new Channel<StreamEvent>();

  channel.onmessage = (chunk) => {
    if (pending.value) pending.value = false;

    switch (chunk.event) {
      case "textDelta": {
        if (!activeText) {
          activeText = pushPart<TextUIPart>(assistantMessage.parts, {
            type: "text",
            text: "",
            state: "streaming",
          });
        }
        activeText.text += chunk.text;
        break;
      }
      case "reasoningDelta": {
        if (!activeReasoning) {
          activeReasoning = pushPart<ReasoningUIPart>(assistantMessage.parts, {
            type: "reasoning",
            text: "",
            state: "streaming",
          });
        }
        activeReasoning.text += chunk.text;
        break;
      }
      case "reasoningDone": {
        markDone(activeReasoning);
        activeReasoning = null;
        break;
      }
      case "toolCallStart": {
        markDone(activeText);
        activeText = null;
        markDone(activeReasoning);
        activeReasoning = null;

        let input: unknown = chunk.arguments;
        try {
          input = JSON.parse(chunk.arguments);
        } catch {
          // Not JSON — keep the raw string.
        }

        const toolPart = pushPart(assistantMessage.parts, {
          type: `tool-${chunk.name}`,
          toolCallId: chunk.id,
          state: "input-available",
          input,
        });
        toolParts.set(chunk.id, toolPart);
        break;
      }
      case "toolCallDelta": {
        break;
      }
      case "toolResult": {
        const toolPart = toolParts.get(chunk.id);
        if (toolPart) {
          toolPart.state = "output-available";
          toolPart.output = chunk.result;
        }
        break;
      }
      case "done": {
        markDone(activeText);
        markDone(activeReasoning);
        break;
      }
      case "error": {
        errorMsg.value = new Error(chunk.message);
        for (const toolPart of toolParts.values()) {
          if (toolPart.state !== "output-available") {
            toolPart.state = "output-error";
            toolPart.errorText = chunk.message;
          }
        }
        markDone(activeText);
        markDone(activeReasoning);
        break;
      }
    }
  };

  try {
    await commands.sendMessage(
      { content: text, role: "user", parts: [], tokens: null },
      channel,
    );
  } catch (error) {
    console.error("AI request failed:", error);
    errorMsg.value = error instanceof Error ? error : new Error(String(error));
    markDone(activeText);
    markDone(activeReasoning);
  } finally {
    streamingId.value = null;
    pending.value = false;
  }
}

const markdownPlugins = [
  shiki({
    languages: [
      html,
      css,
      python,
      sql,
      go,
      rust,
      java,
      c,
      cpp,
      ruby,
      php,
      swift,
      kotlin,
      diff,
      dockerfile,
      xml,
      toml,
      graphql,
    ],
  }),
];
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
              <UChatReasoning
                v-if="isReasoningUIPart(part)"
                :text="part.text"
                :streaming="isPartStreaming(part)"
              >
                <Markdown
                  :value="part.text"
                  :streaming="isPartStreaming(part)"
                  :plugins="markdownPlugins"
                  class="*:first:mt-0 *:last:mb-0"
                />
              </UChatReasoning>

              <UChatTool
                v-else-if="isToolUIPart(part)"
                :text="toolStatusText(part)"
                :streaming="isToolStreaming(part)"
                icon="i-lucide-wrench"
                variant="card"
              >
                <pre
                  class="whitespace-pre-wrap text-xs"
                >{{ formatToolPart(part) }}</pre>
              </UChatTool>

              <template v-else-if="isTextUIPart(part)">
                <Suspense v-if="message.role === 'assistant'">
                  <Markdown
                    :value="part.text"
                    :streaming="isPartStreaming(part)"
                    :plugins="markdownPlugins"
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
        <UChatPrompt
          v-model="input"
          :error="errorMsg"
          class="sticky bottom-6"
          @submit="onSubmit"
        >
          <UChatPromptSubmit :status="status" />
        </UChatPrompt>
      </div>
    </div>
  </div>
</template>
