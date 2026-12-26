<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { Thinking } from "../../bindings";
import { useChatModel } from "../../composables/useChatModel";
import { useProviders } from "../../composables/useProviders";
import { useThinking } from "../../composables/useThinking";
import ThinkingGlyph from "./ThinkingGlyph.vue";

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
const choices = computed(() => [
  { value: 0, label: "Auto", effort: null },
  ...options.value.map((effort, i) => ({
    value: i + 1,
    label: labels[effort],
    effort,
  })),
]);
const open = ref(false);
const preview = ref<number | null>(null);
watch([open, options, lock, position], () => {
  preview.value = null;
});
const shown = computed(() => choices.value[preview.value ?? position.value]);

// Reka defers activation until after focus, which can miss very short key presses.
// Only follow focus within the group, never the popover's initial autofocus.
function followFocus(event: FocusEvent) {
  if (
    event.currentTarget instanceof HTMLElement &&
    event.relatedTarget instanceof HTMLElement &&
    event.currentTarget.contains(event.relatedTarget) &&
    event.target instanceof HTMLButtonElement &&
    !lock.value &&
    Number(event.target.value) !== position.value
  )
    select(Number(event.target.value));
}

let wheelDistance = 0;
function turnDial(event: WheelEvent) {
  if (lock.value || event.ctrlKey || !event.deltaY) return;
  event.preventDefault();
  const delta =
    event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 1 : 32);
  if (wheelDistance * delta < 0) wheelDistance = 0;
  wheelDistance += delta;
  if (Math.abs(wheelDistance) < 64) return;
  const next = position.value - Math.sign(wheelDistance);
  wheelDistance = 0;
  if (!choices.value[next]) return;
  select(next);
  if (event.currentTarget instanceof SVGElement) {
    event.currentTarget.parentElement
      ?.querySelector<HTMLButtonElement>(`[role="radio"][value="${next}"]`)
      ?.focus({ preventScroll: true });
  }
}
const hint = computed(() => {
  if (lock.value) return lock.value;
  if (fallback.value)
    return "Unverified levels. If the model rejects one, choose Auto.";
  switch (shown.value.effort) {
    case null:
      return "Use the model’s default reasoning.";
    case "off":
      return "Request a reply without reasoning.";
    case "minimal":
      return "Use the least reasoning this model offers.";
    case "low":
      return "Favor speed with a little reasoning.";
    case "medium":
      return "Balance response speed and reasoning effort.";
    default:
      return "Higher effort may take longer and use more tokens.";
  }
});
</script>

<template>
  <UPopover
    v-model:open="open"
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
      <ThinkingGlyph class="size-4" :effort="effort" />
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
        class="effort p-4"
        :style="{width:`${Math.max(17,2+choices.length*4.5)}rem` }"
      >
        <div
          class="flex items-center justify-between gap-4 text-sm font-medium"
        >
          <span>Thinking</span>
          <span class="text-primary">
            <span
              v-if="shown.value !== position"
              class="mr-1 text-xs font-normal text-muted"
              >Preview</span
            >
            {{ shown.label }}
          </span>
        </div>
        <template v-if="options.length">
          <ThinkingGlyph
            expanded
            :effort="shown.effort"
            :selection="position"
            @wheel="turnDial"
            @pointerleave="wheelDistance=0"
            class="mx-auto my-2 size-[clamp(4.5rem,calc(20dvh-1rem),7rem)]"
            :class="shown.effort==='off'?'text-muted':'text-primary'"
          />
          <URadioGroup
            aria-label="Thinking effort"
            orientation="horizontal"
            variant="card"
            indicator="hidden"
            :items="choices"
            :model-value="position"
            :disabled="!!lock"
            :ui="{
              fieldset:'flex gap-1',
              item:'min-w-0 flex-1 rounded-lg border-transparent p-0 transition-colors hover:bg-hover has-data-[state=checked]:border-primary/50 has-data-[state=checked]:bg-selected has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-primary',
              wrapper:'w-full min-w-0',
              label:'block w-full text-xs',
            }"
            @update:model-value="select"
            @keydown="preview=null"
            @focusin="followFocus"
            @keydown.enter.prevent="open=false"
          >
            <template #label="{item}">
              <span
                class="flex flex-col items-center gap-1 whitespace-nowrap py-2"
                :class="item.value===position?'font-semibold text-primary':'text-muted hover:text-highlighted'"
                @pointerenter="!lock && $event.pointerType==='mouse' && (preview=item.value)"
                @pointerleave="preview=null"
              >
                <ThinkingGlyph class="size-5" :effort="item.effort" />
                {{ item.label }}
              </span>
            </template>
          </URadioGroup>
        </template>
        <p
          v-if="unsupported && remembered"
          class="mt-3 text-xs leading-relaxed text-muted"
        >
          {{ labels[remembered] }} is unavailable. Replies use Auto.
        </p>
        <p
          v-if="!unsupported || lock"
          class="mt-3 text-xs leading-relaxed text-muted"
          :class="{'min-h-[2lh]':options.length && choices.length<6}"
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
</style>
