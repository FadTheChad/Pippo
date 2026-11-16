<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";

type Direction =
  | "North"
  | "South"
  | "East"
  | "West"
  | "NorthEast"
  | "NorthWest"
  | "SouthEast"
  | "SouthWest";

const handles: { dir: Direction; class: string }[] = [
  { dir: "North", class: "inset-x-2 top-0 h-1 cursor-ns-resize" },
  { dir: "South", class: "inset-x-2 bottom-0 h-1 cursor-ns-resize" },
  { dir: "West", class: "inset-y-2 left-0 w-1 cursor-ew-resize" },
  { dir: "East", class: "inset-y-2 right-0 w-1 cursor-ew-resize" },
  { dir: "NorthWest", class: "top-0 left-0 size-2 cursor-nwse-resize" },
  { dir: "NorthEast", class: "top-0 right-0 size-2 cursor-nesw-resize" },
  { dir: "SouthWest", class: "bottom-0 left-0 size-2 cursor-nesw-resize" },
  { dir: "SouthEast", class: "right-0 bottom-0 size-2 cursor-nwse-resize" },
];

function start(e: MouseEvent, dir: Direction) {
  if (e.button !== 0) return;
  e.preventDefault();
  void getCurrentWindow().startResizeDragging(dir);
}
</script>

<template>
  <div aria-hidden="true">
    <!-- biome-ignore lint/a11y/noStaticElementInteractions: pointer-only window edge, hidden from AT -->
    <div
      v-for="h in handles"
      :key="h.dir"
      class="fixed z-60"
      :class="h.class"
      @mousedown="start($event, h.dir)"
    />
  </div>
</template>
