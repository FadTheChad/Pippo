<script setup lang="ts">
import { computed, ref } from "vue";
import { useProject } from "../../composables/useProject";

const props = defineProps<{
  contextKey: string;
  disabled: boolean;
  contextOnly?: boolean;
}>();
const openedAsContext = ref(false);
const { project, busy, restoreError, attach, disconnect, setAccess } =
  useProject(() => props.contextKey);
const locked = computed(() => props.disabled || busy.value);
const label = computed(() => {
  const folder = project.value;
  if (props.contextOnly) return "Context";
  if (!folder) return restoreError.value ? "Reconnect project" : "Project off";
  const mode = !folder.access.writable
    ? "Read-only"
    : folder.access.autoApply
      ? "Auto-apply"
      : "Review edits";
  return `Project: ${folder.name} · ${mode}`;
});
</script>

<template>
  <UModal
    :key="contextKey"
    :title="contextOnly || openedAsContext ? 'Chat context' : 'Project folder'"
    @update:open="openedAsContext = $event && !!contextOnly"
    description="Your provider can read eligible files in the folder you choose. This chat remembers access and saves file excerpts, search results and applied changes locally."
    :ui="{ content: 'max-w-lg', body: 'space-y-4' }"
  >
    <UButton
      :disabled="!project && locked"
      :color="restoreError ? 'warning' : project ? 'primary' : 'neutral'"
      variant="ghost"
      size="xs"
      :icon="contextOnly ? 'i-lucide-plus' : project?.access.writable ? 'i-lucide-folder-pen' : project ? 'i-lucide-folder-open' : 'i-lucide-folder'"
      :aria-label="label"
      :title="label"
      class="min-w-0 max-w-52"
    >
      <span class="truncate"> {{ project?.name ?? label }}</span>
      <span v-if="project?.access.writable" class="shrink-0 text-muted">{{
        project.access.autoApply?'Auto-apply':'Review edits'
      }}</span>
    </UButton>
    <template #body>
      <slot v-if="contextOnly || openedAsContext" />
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
        <div v-else class="flex flex-col gap-1">
          <span class="text-sm font-medium">Project folder</span
          ><span class="text-xs text-muted">Read-only by default</span>
        </div>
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
          label="Allow file changes"
          :model-value="project.access.writable"
          :disabled="locked"
          :description="project.access.autoApply ? 'Pippo can create and edit files immediately, without asking.' : 'Pippo asks before writing each file.'"
          @update:model-value="setAccess({writable:$event})"
        />
        <USwitch
          label="Auto-apply changes"
          :model-value="project.access.autoApply"
          :disabled="locked"
          :description="project.access.writable ? 'Turn off to review each diff before it is written.' : 'Applies only when file changes are allowed.'"
          @update:model-value="setAccess({autoApply:$event})"
        />
      </template>
    </template>
  </UModal>
</template>
