<script setup lang="ts">
import { greeting } from "../lib/greeting";

defineEmits<{ pick: [text: string] }>();

const headline = greeting(new Date().getHours());

const suggestions = [
  { label: "Explain a concept", prompt: "Explain this in simple terms: " },
  { label: "Debug some code", prompt: "Help me debug this code:\n\n" },
  { label: "Draft an email", prompt: "Draft a short email about " },
  { label: "Make a plan", prompt: "Help me plan " },
];
</script>

<template>
  <div class="flex w-full flex-col gap-6 px-5 pb-10">
    <h2
      class="text-4xl font-light tracking-tight text-balance text-highlighted sm:text-5xl"
    >
      {{ headline }}<span class="text-primary">.</span>
    </h2>

    <div class="flex flex-wrap items-center gap-2">
      <button
        v-for="s in suggestions"
        :key="s.label"
        type="button"
        class="rounded-md border border-default px-3 py-1.5 text-sm text-muted transition-colors hover:border-accented hover:bg-elevated/60 hover:text-highlighted"
        @click="$emit('pick', s.prompt)"
      >
        {{ s.label }}
      </button>
    </div>
  </div>
</template>
