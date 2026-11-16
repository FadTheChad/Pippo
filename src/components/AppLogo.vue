<script setup lang="ts">
withDefaults(defineProps<{ size?: "sm" | "md" }>(), { size: "md" });
</script>

<template>
  <div
    class="flex shrink-0 items-center justify-center rounded-md bg-primary text-inverted"
    :class="size === 'sm' ? 'size-5' : 'size-7'"
    aria-hidden="true"
  >
    <UIcon
      name="i-lucide-sparkles"
      :class="size === 'sm' ? 'size-3' : 'size-4'"
    />
  </div>
</template>
