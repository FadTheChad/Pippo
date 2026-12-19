<script setup lang="ts">
import { computed } from "vue";
import { useProject } from "../../composables/useProject";

const props = defineProps<{ contextKey: string; disabled: boolean }>();
const { project, busy, attach, disconnect, setWritable } = useProject(
  () => props.contextKey,
);
const locked = computed(() => props.disabled || busy.value);
const label = computed(() => {
  const folder = project.value;
  if (!folder) return "Project off";
  const mode = folder.writable ? "Propose changes" : "Read-only";
  return `Project: ${folder.name} · ${mode}`;
});
</script>

<template>
  <UModal
    :key="contextKey"
    title="Project folder"
    description="Access is limited to this chat and this session. Your AI provider can read visible text files through tool calls. Replies saved in chat history may include file excerpts."
    :ui="{ content: 'max-w-lg', body: 'space-y-4' }"
  >
    <UButton
      :disabled="!project && locked"
      :color="project ? 'primary' : 'neutral'"
      variant="ghost"
      size="xs"
      :icon="project?.writable ? 'i-lucide-folder-pen' : project ? 'i-lucide-folder-open' : 'i-lucide-folder'"
      :aria-label="label"
      :title="label"
      class="min-w-8 max-w-36"
    >
      <span class="hidden truncate md:inline">{{
        project?.name ?? 'Project off'
      }}</span>
    </UButton>
    <template #body>
      <div
        v-if="!project"
        class="flex flex-wrap items-center justify-between gap-2"
      >
        <span class="text-sm text-muted">Read-only by default</span>
        <UButton
          :disabled="locked"
          :loading="busy"
          icon="i-lucide-folder-open"
          @click="attach()"
          >Choose folder</UButton
        >
      </div>
      <template v-else>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium break-all">{{ project.name }}</p>
            <p class="text-xs text-muted break-all select-text">
              {{ project.root }}
            </p>
          </div>
          <UButton
            size="sm"
            color="neutral"
            variant="outline"
            :disabled="busy"
            @click="disconnect()"
            >Disconnect</UButton
          >
        </div>
        <USwitch
          label="Propose changes"
          :model-value="project.writable"
          :disabled="locked"
          :description="project.writable ? 'Pippo waits for you to review each edit in chat.' : 'Read-only. Turn on to review edits in chat.'"
          @update:model-value="setWritable"
        />
      </template>
    </template>
  </UModal>
</template>
