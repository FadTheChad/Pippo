<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import { ref } from "vue";
import ModelPicker from "../../ModelPicker.vue";

const short = useMediaQuery("(max-height:600px)");

const props = defineProps<{
  disabled?: boolean;
  generating?: boolean;
  stopping?: boolean;
  label: string;
  scopeLabel: string;
}>();
const emit = defineEmits<{ make: []; stop: [] }>();
const instructions = defineModel<string>("instructions", { required: true });
const open = ref(!!instructions.value);

function submit() {
  if (!props.disabled && !props.generating) emit("make");
}
</script>

<template>
  <div class="mx-auto w-full max-w-3xl">
    <div v-if="generating" class="flex justify-end">
      <UButton
        :label="stopping?'Stopping…':'Stop'"
        :disabled="stopping"
        icon="i-lucide-square"
        color="neutral"
        variant="ghost"
        size="sm"
        @click="emit('stop')"
      />
    </div>
    <UCollapsible
      v-else
      v-model:open="open"
      class="flex flex-col items-stretch"
    >
      <UButton
        :label="label"
        :title="label"
        color="neutral"
        variant="ghost"
        size="sm"
        :trailing-icon="open ? 'i-lucide-chevron-down' : 'i-lucide-chevron-up'"
        :ui="{label:'truncate'}"
        class="max-w-full self-end text-muted"
      />
      <template #content>
        <!-- Instructions are optional, so the button submits even when empty. -->
        <UChatPrompt
          v-model="instructions"
          v-bind="{ autofocus: false }"
          variant="naked"
          :rows="1"
          :maxrows="short?2:4"
          aria-label="Optional note instructions"
          placeholder="Instructions for these notes (optional)"
          class="prompt-frame mx-1 mt-1 mb-2 rounded-2xl bg-default px-2 py-1.5 backdrop-filter-none"
          :ui="{
        body: 'items-center gap-2 px-1',
        base: 'px-2 py-1.5 text-sm/6',
        footer: 'flex min-w-0 flex-wrap items-center justify-between gap-2 px-1 pt-1',
      }"
          @submit="submit"
        >
          <template #footer>
            <div class="min-w-0 flex-1 basis-28"><ModelPicker /></div>
            <span class="min-w-0 max-w-[40%] text-right text-xs text-muted">{{
              scopeLabel
            }}</span>
            <UButton
              label="Make notes"
              size="sm"
              class="shrink-0 rounded-xl"
              :disabled="disabled"
              @click="submit"
            />
          </template>
        </UChatPrompt>
      </template>
    </UCollapsible>
  </div>
</template>
