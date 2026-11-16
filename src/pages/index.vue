<script setup lang="ts">
import { watch } from "vue";
import { useRouter } from "vue-router";
import { useConversations } from "../composables/useConversations";

const router = useRouter();
const { conversations, loaded, loadError, load, create } = useConversations();

watch(
  loaded,
  async (ok) => {
    if (!ok) return;
    const latest = conversations.value.reduce<
      (typeof conversations.value)[number] | null
    >(
      (best, c) =>
        !best || (c.updatedAt ?? 0) > (best.updatedAt ?? 0) ? c : best,
      null,
    );
    if (latest) await router.replace(`/c/${latest.id}`);
    else await create({ replace: true });
  },
  { immediate: true },
);
</script>

<template>
  <div class="flex min-w-0 flex-1 flex-col gap-4 p-6">
    <div v-if="loadError" class="flex flex-col items-start gap-3">
      <p class="text-sm text-muted">Could not load your chats.</p>
      <UButton
        color="neutral"
        variant="outline"
        label="Retry"
        @click="load()"
      />
    </div>
    <div v-else class="mx-auto flex w-full max-w-3xl flex-col gap-4">
      <USkeleton class="h-4 w-2/3" />
      <USkeleton class="h-4 w-1/2" />
      <USkeleton class="h-4 w-3/4" />
    </div>
  </div>
</template>
