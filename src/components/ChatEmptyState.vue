<script setup lang="ts">
import { useConnectWizard } from "../composables/useConnectWizard";
import { useProviders } from "../composables/useProviders";
import { greeting } from "../lib/greeting";
import AppLogo from "./AppLogo.vue";

defineProps<{ chooseModel: boolean }>();
const emit = defineEmits<{ choose: [] }>();
const { providers, loaded } = useProviders();
const { start } = useConnectWizard();

const headline = greeting(new Date().getHours());
</script>

<template>
  <div
    class="hero flex w-full flex-col items-center gap-5 px-5 pb-10 text-center"
  >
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
      @click="start()"
    />
    <UButton
      v-else-if="loaded && chooseModel"
      color="neutral"
      variant="link"
      size="sm"
      trailing-icon="i-lucide-arrow-right"
      label="Choose a model"
      class="pippo-rise text-muted"
      @click="emit('choose')"
    />
  </div>
</template>
<style scoped>
@media (max-height: 600px) {
  .hero {
    gap: 0.5rem;
    padding-bottom: 1rem;
  }
  .hero h2 {
    font-size: 2rem;
    line-height: 1.15;
  }
  .hero .logo {
    width: 2rem;
    height: 2rem;
  }
}
</style>
