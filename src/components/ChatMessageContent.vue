<script setup lang="ts">
import { Markdown } from "@comark/vue";
import { isPartStreaming, isToolStreaming } from "@nuxt/ui/utils/ai";
import {
  isReasoningUIPart,
  isTextUIPart,
  isToolUIPart,
  type UIMessage,
} from "ai";
import { markdownPlugins } from "../lib/markdown";
// biome-ignore lint/correctness/noUnusedImports: used in the template (Biome limitation)
import { formatToolPart, toolStatusText } from "../lib/tools";

defineProps<{ message: UIMessage }>();
</script>

<template>
  <div class="min-w-0 select-text">
    <template
      v-for="(part, index) in message.parts"
      :key="`${message.id}-${part.type}-${index}`"
    >
      <UChatReasoning
        v-if="isReasoningUIPart(part)"
        :text="part.text"
        :streaming="isPartStreaming(part)"
        :default-open="true"
        :auto-close-delay="0"
        icon="i-lucide-brain"
        :ui="{
          root: 'mb-3',
          body: 'ml-1 max-h-72 border-l border-default pl-4 text-muted',
        }"
      >
        <Suspense>
          <Markdown
            :value="part.text"
            :streaming="isPartStreaming(part)"
            :plugins="markdownPlugins"
            class="prose max-w-none *:first:mt-0 *:last:mb-0"
          />
          <template #fallback>
            <p class="whitespace-pre-wrap">{{ part.text }}</p>
          </template>
        </Suspense>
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
            class="prose max-w-none *:first:mt-0 *:last:mb-0"
            caret
          />
          <template #fallback>
            <div class="flex w-full flex-col gap-2">
              <USkeleton class="h-4 w-3/4" />
              <USkeleton class="h-4 w-1/2" />
              <USkeleton class="h-4 w-5/6" />
            </div>
          </template>
        </Suspense>
        <p v-else class="whitespace-pre-wrap">{{ part.text }}</p>
      </template>
    </template>
  </div>
</template>
