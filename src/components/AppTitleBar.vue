<script setup lang="ts">
import { computed } from "vue";
import { useWindowState } from "../composables/useWindowState";
import TabBar from "./TabBar.vue";
import WindowControls from "./WindowControls.vue";

const { isTauri, isMac, fullscreen } = useWindowState();

const showControls = computed(() => isTauri && !isMac && !fullscreen.value);
</script>

<template>
  <header
    data-tauri-drag-region
    class="fixed inset-x-0 top-0 z-40 flex h-(--titlebar-height) items-center border-b border-default bg-muted select-none"
    :class="isMac && !fullscreen ? 'pl-19' : 'pl-1.5'"
  >
    <TabBar class="shrink" />
    <!-- Always leave some empty title bar to drag the window by. -->
    <div data-tauri-drag-region class="h-full min-w-12 flex-1" />
    <WindowControls v-if="showControls" />
  </header>
</template>
