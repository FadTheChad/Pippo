<script setup lang="ts">
import { computed } from "vue";
import { useWindowState } from "../composables/useWindowState";
import AppLogo from "./AppLogo.vue";
import WindowControls from "./WindowControls.vue";

const { isTauri, isMac, fullscreen } = useWindowState();

const showControls = computed(() => isTauri && !isMac && !fullscreen.value);
</script>

<template>
  <header
    data-tauri-drag-region
    class="fixed inset-x-0 top-0 z-40 flex h-(--titlebar-height) items-center border-b border-default bg-muted select-none"
    :class="isMac && !fullscreen ? 'pl-19' : 'pl-3'"
  >
    <div class="pointer-events-none flex items-center gap-2">
      <AppLogo size="sm" />
      <span class="text-xs font-semibold tracking-tight text-muted">Pippo</span>
    </div>
    <div data-tauri-drag-region class="h-full flex-1" />
    <WindowControls v-if="showControls" />
  </header>
</template>
