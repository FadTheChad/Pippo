<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useWindowState } from "../composables/useWindowState";

const { maximized } = useWindowState();
const win = getCurrentWindow();

const base =
  "inline-flex h-full w-11 items-center justify-center text-muted transition-colors focus-visible:outline-offset-[-2px]";
</script>

<template>
  <div class="flex h-full items-stretch">
    <button
      type="button"
      aria-label="Minimize"
      :class="[base, 'hover:bg-elevated hover:text-highlighted']"
      @click="win.minimize()"
    >
      <UIcon name="i-lucide-minus" class="size-4" />
    </button>
    <button
      type="button"
      :aria-label="maximized ? 'Restore' : 'Maximize'"
      :class="[base, 'hover:bg-elevated hover:text-highlighted']"
      @click="win.toggleMaximize()"
    >
      <UIcon
        :name="maximized ? 'i-lucide-copy' : 'i-lucide-square'"
        class="size-3.5"
      />
    </button>
    <button
      type="button"
      aria-label="Close"
      :class="[base, 'hover:bg-error hover:text-inverted']"
      @click="win.close()"
    >
      <UIcon name="i-lucide-x" class="size-4" />
    </button>
  </div>
</template>
