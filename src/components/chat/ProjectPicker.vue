<script setup lang="ts">
import { computed } from "vue";
import { useProject } from "../../composables/useProject";

const props = defineProps<{
  contextKey: string;
  disabled: boolean;
  libraryLabel?: string;
}>();
const modes = [
  {
    value: "read",
    label: "Read only",
    description: "Pippo can read eligible files. It cannot change them.",
  },
  {
    value: "review",
    label: "Review changes",
    description: "Pippo asks you to approve each change before writing a file.",
  },
  {
    value: "auto",
    label: "Apply automatically",
    description: "Pippo can create and edit files without asking first.",
  },
];
const { project, busy, restoreError, attach, disconnect, setAccess } =
  useProject(() => props.contextKey);
const locked = computed(() => props.disabled || busy.value);
const mode = computed<"read" | "auto" | "review">(() =>
  !project.value?.access.writable
    ? "read"
    : project.value.access.autoApply
      ? "auto"
      : "review",
);
const permission = computed(
  () =>
    ({ read: "Read-only", review: "Review edits", auto: "Auto-apply" })[
      mode.value
    ],
);
const folderLabel = computed(() =>
  project.value
    ? `${project.value.name} · ${permission.value}`
    : restoreError.value
      ? "Reconnect project"
      : "",
);
const label = computed(() =>
  ["Context", props.libraryLabel, folderLabel.value]
    .filter(Boolean)
    .join(" · "),
);
function choose(value: string | undefined) {
  if (!value || locked.value || mode.value === value) return;
  void setAccess({ writable: value !== "read", autoApply: value === "auto" });
}
</script>

<template>
  <UModal
    :key="contextKey"
    title="Chat context"
    description="Your provider can read eligible files in the folder you choose. This chat remembers access and saves file excerpts, search results and applied changes locally."
    :ui="{ content: 'max-w-lg', body: 'space-y-4' }"
  >
    <UButton
      :disabled="!project && locked"
      :color="restoreError ? 'warning' : project || libraryLabel ? 'primary' : 'neutral'"
      variant="ghost"
      size="xs"
      :icon="project?.access.writable ? 'i-lucide-folder-pen' : project ? 'i-lucide-folder-open' : libraryLabel ? 'i-lucide-book-open' : 'i-lucide-plus'"
      :aria-label="label"
      :title="label"
      class="min-w-0 max-w-72"
    >
      <span v-if="libraryLabel" class="truncate-label">{{ libraryLabel }}</span>
      <span v-if="project" class="truncate-label"
        >{{ libraryLabel ? '· ' : '' }}{{ project.name }}</span
      >
      <span v-if="project" class="shrink-0 text-muted">{{ permission }}</span>
      <span v-else-if="restoreError || !libraryLabel" class="truncate-label">{{
        folderLabel || 'Context'
      }}</span>
    </UButton>
    <template #body>
      <slot />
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
        <URadioGroup
          legend="Folder access"
          :items="modes"
          :model-value="mode"
          :disabled="locked"
          @update:model-value="choose"
        />
      </template>
    </template>
  </UModal>
</template>
