<script setup lang="ts">
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { greeting } from "../lib/greeting";
import AppLogo from "./AppLogo.vue";

const { providers, loaded } = useProviders();
const { openProviderSettings } = useSettings();

const headline = greeting(new Date().getHours());
</script>

<template>
  <div class="flex w-full flex-col items-center gap-5 px-5 pb-10 text-center">
    <AppLogo size="lg" class="pippo-breathe" />
    <h2
      class="font-display text-4xl font-light tracking-tight text-balance text-highlighted sm:text-5xl"
    >
      {{ headline }}
    </h2>
    <UButton
      v-if="loaded && !providers.length"
      color="neutral"
      variant="link"
      size="sm"
      trailing-icon="i-lucide-arrow-right"
      label="Connect a provider"
      class="pippo-rise text-muted"
      @click="openProviderSettings"
    />
  </div>
</template>
