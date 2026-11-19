<script setup lang="ts">
import { computed } from "vue";
import { type NoteProgress, noteProgressText } from "../../../lib/notes";
import ModelPicker from "../../ModelPicker.vue";

const props = defineProps<{
  disabled?: boolean;
  generating?: boolean;
  progress?: NoteProgress | null;
}>();
const emit = defineEmits<{ make: []; stop: [] }>();
const instructions = defineModel<string>("instructions", { required: true });

const progressText = computed(() => noteProgressText(props.progress));

function submit() {
  if (!props.disabled && !props.generating) emit("make");
}
</script>

<template>
  <form class="shrink-0 border-t border-default p-3" @submit.prevent="submit">
    <div
      class="rounded-lg ring ring-default transition-shadow focus-within:ring-primary/60"
    >
      <UTextarea
        v-model="instructions"
        aria-label="Optional note instructions"
        placeholder="Instructions for these notes (optional)"
        variant="none"
        autoresize
        :rows="1"
        :maxrows="3"
        :disabled="generating"
        class="w-full px-1 pt-1"
        :ui="{ base: 'px-2 py-1.5 text-sm/5' }"
      />
      <div class="flex items-center justify-between gap-3 px-1.5 pb-1.5">
        <ModelPicker />
        <UButton
          v-if="generating"
          type="button"
          label="Stop"
          icon="i-lucide-square"
          color="neutral"
          variant="outline"
          size="sm"
          @click="emit('stop')"
        />
        <UButton
          v-else
          type="submit"
          label="Make notes"
          icon="i-lucide-sparkles"
          size="sm"
          :disabled="disabled"
        />
      </div>
    </div>

    <div v-if="generating" class="mt-2 flex items-center gap-3 px-1">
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
  </form>
</template>
