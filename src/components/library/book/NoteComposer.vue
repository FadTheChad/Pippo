<script setup lang="ts">
import { computed } from "vue";
import {
  type NotePhase,
  type NoteProgress,
  noteProgressText,
} from "../../../lib/notes";
import ModelPicker from "../../ModelPicker.vue";

const props = defineProps<{
  disabled?: boolean;
  generating?: boolean;
  progress?: NoteProgress | null;
  phase?: NotePhase;
}>();
const emit = defineEmits<{ make: []; stop: [] }>();
const instructions = defineModel<string>("instructions", { required: true });

const progressText = computed(() =>
  noteProgressText(props.progress, props.phase),
);

function submit() {
  if (!props.disabled && !props.generating) emit("make");
}
</script>

<template>
  <div class="mx-auto w-full max-w-3xl">
    <!-- Instructions are optional, so the button submits even when empty. -->
    <UChatPrompt
      v-model="instructions"
      :status="generating ? 'streaming' : 'ready'"
      :disabled="generating"
      variant="naked"
      :rows="1"
      :maxrows="4"
      aria-label="Optional note instructions"
      placeholder="Instructions for these notes (optional)"
      class="prompt-surface"
      :ui="{
        body: 'items-center gap-2 px-1',
        base: 'px-2 py-1.5 text-sm/6',
        footer: 'flex items-center justify-between gap-2 px-1 pt-1',
      }"
      @submit="submit"
    >
      <template #footer>
        <ModelPicker />
        <UButton
          v-if="generating"
          label="Stop"
          icon="i-lucide-square"
          color="neutral"
          variant="outline"
          size="sm"
          class="rounded-xl"
          @click="emit('stop')"
        />
        <UButton
          v-else
          label="Make notes"
          icon="i-lucide-sparkles"
          size="sm"
          class="rounded-xl"
          :disabled="disabled"
          @click="submit"
        />
      </template>
    </UChatPrompt>

    <div v-if="generating" class="mt-2 flex items-center gap-3 px-3">
      <UProgress
        :model-value="progress ? progress.index + 1 : null"
        :max="progress?.total || 100"
        size="2xs"
        class="min-w-0 flex-1"
        :get-value-text="() => progressText"
      />
      <span class="shrink-0 text-xs text-dimmed tabular-nums">
        {{ progressText }}
      </span>
      <span
        v-if="progress?.title"
        class="min-w-0 flex-1 truncate text-xs text-muted"
      >
        {{ progress.title }}
      </span>
    </div>
  </div>
</template>
