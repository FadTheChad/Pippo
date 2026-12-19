<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import ModelPicker from "../../ModelPicker.vue";

const short = useMediaQuery("(max-height:600px)");

const props = defineProps<{
  disabled?: boolean;
  generating?: boolean;
  stopping?: boolean;
  label: string;
}>();
const emit = defineEmits<{ make: []; stop: [] }>();
const instructions = defineModel<string>("instructions", { required: true });

function submit() {
  if (!props.disabled && !props.generating) emit("make");
}
</script>

<template>
  <div class="mx-auto w-full max-w-3xl">
    <!-- Instructions are optional, so the button submits even when empty. -->
    <UChatPrompt
      v-model="instructions"
      v-bind="{ autofocus: false }"
      :disabled="generating"
      variant="naked"
      :rows="1"
      :maxrows="short?2:4"
      aria-label="Optional note instructions"
      placeholder="Instructions for these notes (optional)"
      class="prompt-frame rounded-2xl bg-default px-3 py-2.5 backdrop-filter-none"
      :ui="{
        body: 'items-center gap-2 px-1',
        base: 'px-2 py-1.5 text-sm/6',
        footer: 'flex items-center justify-between gap-2 px-1 pt-1',
      }"
      @submit="submit"
    >
      <template #footer>
        <ModelPicker :disabled="generating" />
        <UButton
          v-if="generating"
          :label="stopping?'Stopping…':'Stop'"
          :disabled="stopping"
          icon="i-lucide-square"
          color="neutral"
          variant="outline"
          size="sm"
          class="rounded-xl"
          @click="emit('stop')"
        />
        <UButton
          v-else
          :label="label"
          :title="label"
          :ui="{label:'truncate'}"
          size="sm"
          class="min-w-0 max-w-[65%] rounded-xl"
          :disabled="disabled"
          @click="submit"
        />
      </template>
    </UChatPrompt>
  </div>
</template>
