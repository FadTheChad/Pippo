<script setup lang="ts">
import { computed } from "vue";
import type { Thinking } from "../../bindings";

const props = defineProps<{
  effort: Thinking | null;
  expanded?: boolean;
  selection?: number;
}>();
const petals = {
  off: 0,
  minimal: 1,
  low: 2,
  medium: 3,
  high: 5,
  extraHigh: 6,
  max: 8,
} satisfies Record<Thinking, number>;
const count = computed(() => (props.effort ? petals[props.effort] : 0));
// Keep the same orbits mounted so a new target can interrupt a morph mid-flight.
const orbits = computed(() => {
  const n = count.value;
  const width = n === 1 ? 1 : 0.6 - n * 0.035;
  return Array.from({ length: props.expanded ? petals.max : n }, (_, i) => ({
    opacity: i < n ? 1 : 0,
    transform: `rotate(${(i * 180) / (i < n ? n : petals.max)}deg) scale(${i < n ? 1 : 0.15}, ${i < n ? width : 0.15})`,
  }));
});
</script>

<template>
  <svg
    aria-hidden="true"
    :viewBox="expanded ? '-56 -56 112 112' : '-49 -49 98 98'"
    fill="none"
    stroke="currentColor"
    :stroke-width="expanded ? 1.5 : 6"
    class="glyph"
    :class="{ expanded }"
  >
    <g v-if="expanded" :style="{transform:`rotate(${count*32}deg)`}">
      <circle
        r="52"
        pathLength="120"
        stroke-dasharray="0.3 1.7"
        stroke-width="3"
        opacity=".38"
      />
      <circle cx="52" r="2.4" fill="currentColor" stroke="none" />
      <circle cx="-52" r="2.4" fill="currentColor" stroke="none" />
    </g>
    <g class="symbol" :class="{ hiddenSymbol: effort !== null }">
      <circle v-if="expanded" r="40" stroke-dasharray="2 5" opacity=".45" />
      <path
        d="M0-43 Q4-4 43 0 Q4 4 0 43 Q-4 4-43 0 Q-4-4 0-43Z"
        fill="currentColor"
        fill-opacity=".14"
        stroke-linejoin="round"
      />
      <path
        v-if="expanded"
        d="M0-26 Q2-2 26 0 Q2 2 0 26 Q-2 2-26 0 Q-2-2 0-26Z"
        fill="currentColor"
        fill-opacity=".4"
      />
    </g>
    <g class="symbol" :class="{hiddenSymbol: effort !== 'off'}">
      <circle r="38" />
      <path d="M-27 27 L27-27" />
    </g>
    <g :style="{transform:`rotate(${count*24}deg)`}">
      <circle
        v-for="(style, i) in orbits"
        :key="i"
        :style="style"
        r="42"
        vector-effect="non-scaling-stroke"
        :stroke-width="expanded ? 1.4 : 1.15"
        fill="currentColor"
        fill-opacity=".04"
      />
    </g>
    <g
      v-if="expanded"
      :style="{transform:`rotate(${-count*24}deg) scale(.74)`}"
      opacity=".52"
    >
      <circle
        v-for="(style, i) in orbits"
        :key="i"
        :style="style"
        r="42"
        stroke-width="1"
        vector-effect="non-scaling-stroke"
      />
    </g>
    <circle v-if="expanded" :key="selection" class="ripple" r="50" />
    <circle
      v-if="effort !== 'off'"
      :r="expanded ? 3 : 6"
      fill="currentColor"
      stroke="none"
    />
  </svg>
</template>

<style scoped>
.glyph {
  display: block;
  flex-shrink: 0;
}
.symbol.hiddenSymbol {
  opacity: 0;
  transform: rotate(-45deg) scale(0.25);
}
.expanded {
  animation: unfold var(--motion-layout) var(--ease-soft);
}
.expanded > g,
.expanded circle {
  transition:
    transform var(--motion-layout) var(--ease-soft),
    opacity var(--motion-normal);
}
.ripple {
  opacity: 0;
  animation: ripple var(--motion-layout) var(--ease-soft);
}
@keyframes ripple {
  from {
    opacity: 0.7;
    transform: scale(0.45);
  }
  to {
    opacity: 0;
    transform: scale(1.05);
  }
}
@keyframes unfold {
  from {
    opacity: 0;
    transform: rotate(-30deg) scale(0.65);
  }
}
</style>
