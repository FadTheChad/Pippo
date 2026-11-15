<script setup lang="ts">
defineEmits<{ pick: [text: string] }>();

const suggestions = [
  { icon: "i-lucide-lightbulb", text: "Explain a concept simply" },
  { icon: "i-lucide-code", text: "Help me debug some code" },
  { icon: "i-lucide-pen-line", text: "Draft a short email" },
  { icon: "i-lucide-list-checks", text: "Plan my week" },
];
</script>

<template>
  <div
    class="fade-in flex flex-1 flex-col items-center justify-center gap-6 py-10 text-center"
  >
    <div
      class="flex size-12 items-center justify-center rounded-md bg-primary text-inverted"
    >
      <UIcon name="i-lucide-sparkles" class="size-6" />
    </div>
    <div>
      <h2 class="text-xl font-semibold text-highlighted">How can I help?</h2>
      <p class="mt-1 text-sm text-muted">Ask anything or pick a suggestion.</p>
    </div>
    <div class="flex max-w-xl flex-wrap justify-center gap-2">
      <UButton
        v-for="s in suggestions"
        :key="s.text"
        :icon="s.icon"
        :label="s.text"
        color="neutral"
        variant="outline"
        size="sm"
        @click="$emit('pick', s.text)"
      />
    </div>
  </div>
</template>
