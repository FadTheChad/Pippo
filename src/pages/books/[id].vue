<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import BookView from "../../components/library/BookView.vue";

const route = useRoute();
const bookId = computed(() => {
  const id = (route.params as Record<string, unknown>).id;
  return typeof id === "string" ? id : null;
});
</script>

<template>
  <BookView v-if="bookId" :key="bookId" :book-id="bookId" />
</template>
