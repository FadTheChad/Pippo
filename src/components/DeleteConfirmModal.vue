<script setup lang="ts">
const open = defineModel<boolean>("open", { required: true });
defineProps<{ title: string; description: string }>();
defineEmits<{ confirm: [] }>();
</script>

<template>
  <UModal
    v-model:open="open"
    :title="title"
    :description="description"
    :ui="{ footer: 'justify-end' }"
  >
    <template #footer>
      <UButton color="neutral" variant="outline" @click="open = false">
        Cancel
      </UButton>
      <UButton color="error" @click="$emit('confirm')">Delete</UButton>
    </template>
  </UModal>
</template>
