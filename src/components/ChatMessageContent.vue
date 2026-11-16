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
import { formatToolPart, toolStatusText, toolSuffix } from "../lib/tools";

defineProps<{ message: UIMessage; streaming?: boolean }>();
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
        :streaming="streaming && isPartStreaming(part)"
        :default-open="streaming"
        icon="i-lucide-brain"
        :ui="{
          root: 'mb-3',
          body: 'ml-1 max-h-72 border-l border-default pl-4 text-muted',
        }"
      >
        <Suspense>
          <Markdown
            :value="part.text"
            :streaming="streaming && isPartStreaming(part)"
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
        :text="toolStatusText(part, streaming)"
        :suffix="toolSuffix(part)"
        :icon="part.state === 'output-error' ? 'i-lucide-circle-x' : 'i-lucide-wrench'"
        :loading="streaming && isToolStreaming(part)"
        :streaming="streaming && isToolStreaming(part)"
        :ui="
          part.state === 'output-error'
            ? { leadingIcon: 'text-error', label: 'text-error' }
            : undefined
        "
        variant="card"
        class="mb-3"
      >
        <pre
          class="max-h-72 overflow-auto whitespace-pre-wrap break-words font-mono text-xs"
          :class="part.state === 'output-error' ? 'text-error' : 'text-muted'"
        >{{ formatToolPart(part) }}</pre>
      </UChatTool>

      <template v-else-if="isTextUIPart(part)">
        <Suspense v-if="message.role === 'assistant'">
          <Markdown
            :value="part.text"
            :streaming="streaming && isPartStreaming(part)"
            :plugins="markdownPlugins"
            class="prose max-w-none *:first:mt-0 *:last:mb-0"
            :caret="streaming && isPartStreaming(part)"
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
