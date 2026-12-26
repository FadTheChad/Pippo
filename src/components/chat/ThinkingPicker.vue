<script setup lang="ts">
import { computed } from "vue";
import type { Thinking } from "../../bindings";
import { useChatModel } from "../../composables/useChatModel";
import { useProviders } from "../../composables/useProviders";
import { useThinking } from "../../composables/useThinking";

const props = defineProps<{
  conversationId: string | null;
  contextKey: string;
  locked: boolean;
}>();
const { model, picking } = useChatModel(() => props.conversationId);
const { providers, loaded, loadError } = useProviders();
const kind = computed(
  () => providers.value.find((p) => p.id === model.value?.providerId)?.kind,
);
const {
  options,
  position,
  select,
  effort,
  remembered,
  loading,
  unavailable,
  fallback,
} = useThinking(
  computed(() => props.contextKey),
  model,
  kind,
);
const labels: Record<Thinking, string> = {
  off: "Off",
  minimal: "Minimal",
  low: "Low",
  medium: "Medium",
  high: "High",
  extraHigh: "Extra high",
  max: "Max",
};
const unsupported = computed(
  () => !!remembered.value && !effort.value && !loading.value,
);
const label = computed(() => (effort.value ? labels[effort.value] : "Auto"));
const lock = computed(() => {
  if (loadError.value || unavailable.value)
    return "Could not load thinking levels.";
  if (!loaded.value || loading.value || picking.value)
    return "Loading model settings…";
  if (!kind.value || !model.value?.model)
    return "Choose a model to adjust thinking.";
  if (props.locked) return "Available when this reply finishes.";
  if (!options.value.length)
    return "This model has no adjustable thinking levels.";
  return "";
});
const hint = computed(
  () =>
    lock.value ||
    (fallback.value
      ? "Unverified levels. If the model rejects one, choose Auto."
      : effort.value === "off"
        ? "Request a reply without reasoning."
        : effort.value
          ? "Higher effort may take longer and use more tokens."
          : "Use the model’s default reasoning."),
);
const bars = Array.from({ length: 47 }, (_, index) => {
  const x = index / 46;
  return {
    x,
    peak:
      0.24 +
      0.76 * Math.sin(Math.PI * x) ** 2 * (0.42 + 0.58 * Math.cos(12 * x) ** 2),
  };
});
const strength = computed(() =>
  effort.value === "off"
    ? 0
    : position.value
      ? position.value / options.value.length
      : 0.52,
);
const tone = computed(() =>
  effort.value === "off"
    ? "var(--ui-text-muted)"
    : !position.value
      ? "var(--ui-primary)"
      : strength.value > 0.85
        ? "var(--ui-warning)"
        : strength.value > 0.45
          ? "var(--ui-primary)"
          : "var(--ui-info)",
);
</script>

<template>
  <UPopover
    :content="{side:'top',align:'end',sideOffset:12}"
    :ui="{content:'rounded-2xl shadow-lg'}"
  >
    <UButton
      size="xs"
      variant="ghost"
      :color="position?'primary':'neutral'"
      :aria-label="`Thinking: ${label}`"
      :title="unsupported ? 'Saved thinking level unavailable · using Auto' : `Thinking: ${label}`"
      class="gap-1.5 px-2"
    >
      <span class="inline-flex h-4 items-center gap-0.5" aria-hidden="true">
        <span
          v-for="(height, i) in [5,11,16,9,5]"
          :key="i"
          class="w-0.5 rounded-full bg-current transition-[height]"
          :style="{height:`${3+height*strength*0.8}px` }"
        />
      </span>
      <span :class="{'hidden @sm/composer:inline': !remembered}">{{
        remembered ? label : 'Thinking'
      }}</span>
      <UIcon
        v-if="unsupported"
        name="i-lucide-circle-alert"
        class="size-3.5 text-warning"
      />
    </UButton>
    <template #content>
      <div
        class="effort anchored-menu p-4"
        :style="{'--tone':tone,width:`${Math.max(16,12+options.length)}rem` }"
      >
        <div
          class="flex items-center justify-between gap-4 text-sm font-medium"
        >
          <span>Thinking</span><span class="effort-label">{{ label }}</span>
        </div>
        <div
          aria-hidden="true"
          class="wave mt-3 flex h-12 items-center justify-between gap-0.5"
        >
          <span
            v-for="({ x, peak }, i) in bars"
            :key="i"
            class="h-full w-[3px] rounded-full"
            :style="{transform:`scaleY(${0.08+peak*strength*0.92})`,backgroundColor:`color-mix(in oklch, var(--tone) ${Math.round(42+58*x)}%, var(--ui-primary))`,transitionDelay:`${Math.round(x*80)}ms` }"
          />
        </div>
        <USlider
          class="mt-1 h-7 cursor-pointer"
          aria-label="Thinking effort"
          :aria-valuetext="label"
          :ui="{track:'bg-elevated h-1.5', range:'bg-(--tone) transition-colors',thumb:'ring-(--tone) size-4 shadow-sm'}"
          :max="options.length||1"
          :disabled="!!lock"
          :model-value="position"
          @update:model-value="select"
        />
        <div
          v-if="options.length"
          class="flex justify-between px-1.5"
          aria-hidden="true"
        >
          <span
            v-for="n in options.length+1"
            :key="n"
            class="size-1 rounded-full"
            :class="n-1===position?'bg-(--tone)':'bg-accented'"
          />
        </div>
        <div
          v-if="options.length"
          class="mt-1 flex justify-between text-xs text-muted"
        >
          <button
            type="button"
            :disabled="!!lock"
            class="hover:text-highlighted"
            @click="select(0)"
          >
            Auto
          </button>
          <button
            type="button"
            :disabled="!!lock"
            class="hover:text-highlighted"
            @click="select(options.length)"
          >
            {{ labels[options[options.length-1]] }}
          </button>
        </div>
        <p
          v-if="unsupported && remembered"
          class="mt-3 text-xs leading-relaxed text-muted"
        >
          {{ labels[remembered] }} is unavailable. Replies use Auto.
        </p>
        <p
          v-if="!unsupported || lock"
          class="mt-3 text-xs leading-relaxed text-muted"
        >
          {{ hint }}
        </p>
        <UButton
          v-if="unsupported"
          variant="link"
          color="neutral"
          size="xs"
          class="mt-1 px-0"
          label="Reset to Auto"
          :disabled="locked || picking"
          @click="select(0)"
        />
      </div>
    </template>
  </UPopover>
</template>
<style scoped>
.effort {
  max-width: calc(100vw - 2rem);
}
.effort-label {
  color: color-mix(in oklch, var(--tone) 52%, var(--ui-text));
  transition: color var(--motion-layout);
}
.wave span {
  transition:
    transform var(--motion-dock) var(--ease-soft),
    background-color var(--motion-layout) ease;
}
</style>
