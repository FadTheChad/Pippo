<script lang="ts">
import { Math as ComarkMath } from "@comark/plugin-katex/vue";
import { caret, fade } from "comark/effects";

const components = { math: ComarkMath };
const caretEffects = [caret()];
const fadeEffects = [fade({ delay: 0, duration: 120 }), ...caretEffects];
</script>
<script setup lang="ts">
import { Markdown } from "@comark/vue";
import { usePreferredReducedMotion } from "@vueuse/core";
import { markdownPlugins } from "../lib/markdown";

defineProps<{ text: string; streaming?: boolean; fadeIn?: boolean }>();
const motion = usePreferredReducedMotion();
</script>
<template
  ><Suspense
    ><Markdown
      :value="text"
      :streaming="!!streaming"
      :plugins="markdownPlugins"
      :components="components"
      :effects="motion==='reduce'?undefined:fadeIn?fadeEffects:caretEffects"
      class="prose min-w-0 max-w-none wrap-anywhere select-text *:first:mt-0 *:last:mb-0"
    /><template #fallback
      ><p class="whitespace-pre-wrap">{{ text }}</p></template
    ></Suspense
  ></template
>
