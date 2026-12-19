<script setup lang="ts">
import { computed } from "vue";
import { useProject } from "../../composables/useProject";

const props = defineProps<{ contextKey: string; disabled: boolean }>();
const { project, busy, restoreError, attach, disconnect, setWritable } =
  useProject(() => props.contextKey);
const locked = computed(() => props.disabled || busy.value);
const label = computed(() => {
  const folder = project.value;
  if (!folder) return restoreError.value ? "Reconnect project" : "Project off";
  const mode = folder.writable ? "Propose changes" : "Read-only";
  return `Project: ${folder.name} · ${mode}`;
});
</script>

<template>
  <UModal
    :key="contextKey"
    title="Project folder"
    description="This chat remembers the folder and its permissions. Your provider can read eligible files. File excerpts, search results and approved changes are saved in local chat history."
    :ui="{ content: 'max-w-lg', body: 'space-y-4' }"
  >
    <UButton
      :disabled="!project && locked"
      :color="restoreError ? 'warning' : project ? 'primary' : 'neutral'"
      variant="ghost"
      size="xs"
      :icon="project?.writable ? 'i-lucide-folder-pen' : project ? 'i-lucide-folder-open' : 'i-lucide-folder'"
      :aria-label="label"
      :title="label"
      class="min-w-8 max-w-36"
    >
      <span class="hidden truncate md:inline">{{
        project?.name ?? label
      }}</span>
    </UButton>
    <template #body>
      <div
        v-if="!project"
        class="flex flex-wrap items-center justify-between gap-2"
      >
        <template v-if="restoreError">
          <p class="w-full text-sm text-muted">{{ restoreError }}</p>
          <UButton
            variant="ghost"
            color="neutral"
            :disabled="locked"
            @click="disconnect()"
            >Forget folder</UButton
          >
        </template>
        <span v-else class="text-sm text-muted">Read-only by default</span>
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
