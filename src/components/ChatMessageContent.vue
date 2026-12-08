<script lang="ts">
import { Math as ComarkMath } from "@comark/plugin-katex/vue";
import { caret } from "comark/effects";

const markdownComponents = { math: ComarkMath };
const assistantEffects = [caret()];
</script>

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
            :components="markdownComponents"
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
        :ui="{
          body: 'max-h-72',
          ...(part.state === 'output-error'
            ? { leadingIcon: 'text-error', label: 'text-error' }
            : {}),
        }"
        variant="card"
        class="mb-3"
      >
        <template v-if="formatToolPart(part)" #default>
          <pre
            class="whitespace-pre-wrap break-words font-mono text-xs"
            :class="part.state === 'output-error' ? 'text-error' : 'text-muted'"
          >{{ formatToolPart(part) }}</pre>
        </template>
      </UChatTool>

      <template v-else-if="isTextUIPart(part)">
        <Suspense v-if="message.role === 'assistant'">
          <Markdown
            :value="part.text"
            :streaming="streaming && isPartStreaming(part)"
            :plugins="markdownPlugins"
            :components="markdownComponents"
            class="prose max-w-none *:first:mt-0 *:last:mb-0"
            :effects="assistantEffects"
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
