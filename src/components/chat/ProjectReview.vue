<script setup lang="ts">
import type { ProjectChange } from "../../bindings";
import ProjectDiffView from "./ProjectDiffView.vue";

defineProps<{ change: ProjectChange; busy: boolean }>();
const emit = defineEmits<{ decide: [apply: boolean] }>();
</script>
<template>
  <ProjectDiffView
    :change="change"
    :label="change.before===null?'Create':!change.after?'Clear':'Edit'"
    pending
  >
    <UButton
      label="Decline"
      :aria-label="`Decline change to ${change.path}`"
      color="neutral"
      variant="ghost"
      size="sm"
      :disabled="busy"
      @click="emit('decide',false)"
    />
    <UButton
      label="Apply"
      :aria-label="`Apply change to ${change.path}`"
      icon="i-lucide-check"
      size="sm"
      :disabled="busy"
      @click="emit('decide',true)"
    />
  </ProjectDiffView>
</template>
