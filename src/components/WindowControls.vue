<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useWindowState } from "../composables/useWindowState";
import { notifyError } from "../lib/notify";

const { maximized } = useWindowState();
const win = getCurrentWindow();

const base =
  "inline-flex h-full w-11 items-center justify-center text-muted transition-colors focus-visible:outline-offset-[-2px]";

async function control(action: "minimize" | "toggleMaximize" | "close") {
  try {
    await win[action]();
  } catch (error) {
    const verb =
      action === "toggleMaximize"
        ? maximized.value
          ? "restore"
          : "maximize"
        : action;
    notifyError(`Could not ${verb} the window`, error);
  }
}
</script>

<template>
  <div class="flex h-full shrink-0 items-stretch">
    <button
      type="button"
      aria-label="Minimize"
      title="Minimize"
      :class="[base, 'hover:bg-hover hover:text-highlighted']"
      @click="control('minimize')"
    >
      <UIcon name="i-lucide-minus" class="size-4" />
    </button>
    <button
      type="button"
      :aria-label="maximized ? 'Restore' : 'Maximize'"
      :title="maximized ? 'Restore' : 'Maximize'"
      :class="[base, 'hover:bg-hover hover:text-highlighted']"
      @click="control('toggleMaximize')"
    >
      <UIcon
        :name="maximized ? 'i-lucide-copy' : 'i-lucide-square'"
        class="size-3.5"
      />
    </button>
    <button
      type="button"
      aria-label="Close window"
      title="Close window"
      :class="[base, 'hover:bg-error hover:text-inverted']"
      @click="control('close')"
    >
      <UIcon name="i-lucide-x" class="size-4" />
    </button>
  </div>
</template>
