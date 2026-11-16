<script setup lang="ts">
import { useConversationMenu } from "../composables/useConversationMenu";

const { deleteOpen, deleteTarget, confirmDelete } = useConversationMenu();
</script>

<template>
  <UModal
    v-model:open="deleteOpen"
    title="Delete chat?"
    :description="`“${deleteTarget?.title ?? ''}” and its messages will be permanently deleted.`"
    :ui="{ footer: 'justify-end' }"
  >
    <template #footer>
      <UButton color="neutral" variant="outline" @click="deleteOpen = false">
        Cancel
      </UButton>
      <UButton color="error" @click="confirmDelete">Delete</UButton>
    </template>
  </UModal>
</template>
