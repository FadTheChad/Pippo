<script setup lang="ts">
import { useSettings } from "../composables/useSettings";
import ModelChip from "./ModelChip.vue";

defineEmits<{ pick: [text: string] }>();

const {
  configured,
  loaded,
  openProviderSettings: openSettings,
} = useSettings();

const suggestions = [
  {
    icon: "i-lucide-lightbulb",
    title: "Explain a concept",
    description: "Break down an idea in plain words",
    prompt: "Explain this in simple terms: ",
  },
  {
    icon: "i-lucide-code",
    title: "Debug some code",
    description: "Find out why something misbehaves",
    prompt: "Help me debug this code:\n\n",
  },
  {
    icon: "i-lucide-pen-line",
    title: "Draft a message",
    description: "An email, a note, a reply",
    prompt: "Draft a short email about ",
  },
  {
    icon: "i-lucide-list-checks",
    title: "Plan something",
    description: "Turn a goal into clear steps",
    prompt: "Help me plan ",
  },
];
</script>

<template>
  <div class="flex w-full flex-col items-center gap-6 pb-8 text-center">
    <div class="relative">
      <div
        class="absolute -inset-3 rounded-2xl bg-primary/15 blur-xl"
        aria-hidden="true"
      />
      <div
        class="relative flex size-14 items-center justify-center rounded-xl bg-primary text-inverted shadow-lg shadow-primary/20"
      >
        <UIcon name="i-lucide-sparkles" class="size-7" />
      </div>
    </div>

    <div class="space-y-1.5">
      <h2 class="text-3xl font-semibold tracking-tight text-highlighted">
        How can I help?
      </h2>
      <p class="text-sm text-muted">
        Ask anything, or start from a suggestion.
      </p>
    </div>

    <div class="flex h-8 items-center justify-center">
      <template v-if="loaded">
        <UButton
          v-if="!configured"
          label="Connect a provider"
          icon="i-lucide-plug-zap"
          size="md"
          @click="openSettings"
        />
        <ModelChip v-else />
      </template>
    </div>

    <div class="grid w-full max-w-xl grid-cols-1 gap-2 sm:grid-cols-2">
      <button
        v-for="s in suggestions"
        :key="s.title"
        type="button"
        class="group flex items-start gap-3 rounded-lg border border-default bg-default/60 p-3 text-left transition-colors hover:border-accented hover:bg-elevated/60"
        @click="$emit('pick', s.prompt)"
      >
        <span
          class="flex size-8 shrink-0 items-center justify-center rounded-md bg-primary/10 text-primary"
        >
          <UIcon :name="s.icon" class="size-4" />
        </span>
        <span class="min-w-0">
          <span class="block text-sm font-medium text-highlighted">{{
            s.title
          }}</span>
          <span class="block text-xs text-muted">{{ s.description }}</span>
        </span>
      </button>
    </div>
  </div>
</template>
