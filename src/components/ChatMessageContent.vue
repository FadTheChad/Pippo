<script setup lang="ts">
import { isPartStreaming, isToolStreaming } from "@nuxt/ui/utils/ai";
import {
  getToolName,
  isReasoningUIPart,
  isTextUIPart,
  isToolUIPart,
  type UIMessage,
} from "ai";
import { computed } from "vue";
import { citationKey, citations } from "../lib/sources";
import { formatToolPart, toolStatusText, toolSuffix } from "../lib/tools";
import AppMarkdown from "./AppMarkdown.vue";
import ProjectHistory from "./chat/ProjectHistory.vue";
import StudyCitations from "./chat/StudyCitations.vue";

const props = defineProps<{
  message: UIMessage;
  streaming?: boolean;
  reviewing?: boolean;
}>();
const sources = computed(() => [
  ...new Map(
    props.message.parts
      .filter(isToolUIPart)
      .flatMap(citations)
      .map((c) => [citationKey(c), c]),
  ).values(),
]);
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
        <AppMarkdown
          fade-in
          :text="part.text"
          :streaming="streaming && isPartStreaming(part)"
        />
      </UChatReasoning>

      <ProjectHistory
        v-else-if="isToolUIPart(part) && part.state==='output-available' && getToolName(part).startsWith('project_')"
        :part="part"
      />
      <UChatTool
        v-else-if="isToolUIPart(part) && getToolName(part)!=='selected_source' && !(reviewing && isToolStreaming(part) && ['project_edit','project_write'].includes(getToolName(part)))"
        :text="toolStatusText(part, streaming)"
        :suffix="toolSuffix(part)"
        :icon="part.state === 'output-error' ? 'i-lucide-circle-x' : 'i-lucide-wrench'"
        :loading="streaming && isToolStreaming(part)"
        :streaming="streaming && isToolStreaming(part)"
        :ui="{
          trigger:'gap-2 py-1.5',label:'flex min-w-0 items-baseline gap-2 text-xs font-medium',suffix:'truncate font-mono text-xs',trailingIcon:'size-3.5',
          body: 'max-h-72 overflow-auto bg-muted/50 rounded-lg p-3',
          ...(part.state === 'output-error'
            ? { leadingIcon: 'text-error', label: 'text-error' }
            : {}),
        }"
        :unmount-on-hide="true"
        :default-open="part.state==='output-error'"
        class="my-1"
      >
        <template v-if="formatToolPart(part)" #default>
          <pre
            class="whitespace-pre-wrap break-words font-mono text-xs"
            :class="part.state === 'output-error' ? 'text-error' : 'text-muted'"
          >{{ formatToolPart(part) }}</pre>
        </template>
      </UChatTool>

      <template v-else-if="isTextUIPart(part)">
        <AppMarkdown
          v-if="message.role==='assistant'"
          fade-in
          :text="part.text"
          :streaming="streaming && isPartStreaming(part)"
        />
        <p v-else class="whitespace-pre-wrap">{{ part.text }}</p>
      </template>
    </template>
    <StudyCitations v-if="sources.length" :items="sources" />
  </div>
</template>
