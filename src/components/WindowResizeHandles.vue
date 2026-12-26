<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { notifyError } from "../lib/notify";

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

function start(e: PointerEvent, dir: Direction) {
  if (e.button !== 0 || !e.isPrimary) return;
  e.preventDefault();
  void getCurrentWindow()
    .startResizeDragging(dir)
    .catch((error) => {
      notifyError("Could not resize the window", error);
    });
}
</script>

<template>
  <div aria-hidden="true">
    <div
      v-for="h in handles"
      :key="h.dir"
      class="fixed z-60 touch-none select-none"
      :class="h.class"
      @pointerdown="start($event, h.dir)"
    />
  </div>
</template>
