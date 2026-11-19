<script setup lang="ts">
import type { Viewer } from "@embedpdf/viewer-vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useColorMode } from "@vueuse/core";
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  shallowRef,
  watch,
} from "vue";
import type { SectionDto } from "../../../bindings";

const props = defineProps<{
  bookId: string;
  pdfPath: string;
  section?: SectionDto | null;
  navigationRequest: number;
}>();

// Keep the PDF engine and its UI out of the initial chat bundle.
const PDFViewer = defineAsyncComponent(async () => {
  return (await import("@embedpdf/viewer-vue")).PDFViewer;
});

const mode = useColorMode();
const viewerTheme = computed(() =>
  mode.value === "auto" ? "system" : mode.value,
);
const source = computed(() => convertFileSrc(props.pdfPath));
const features = { "documents.open": false, "documents.tabs": false };
const viewer = shallowRef<Viewer | null>(null);
let stopOpened: (() => void) | undefined;

function goToSection() {
  const page = Math.max(1, props.section?.startPage ?? 1);
  viewer.value?.tryGet("stage")?.goToPage(page - 1);
}

function onReady(ready: Viewer) {
  stopOpened?.();
  viewer.value = ready;
  // Section clicks can arrive before the engine has opened the document.
  stopOpened = ready.documents.onOpened(goToSection);
  goToSection();
}

watch(
  () => [props.navigationRequest, props.section?.id, props.section?.startPage],
  goToSection,
);

onBeforeUnmount(() => {
  stopOpened?.();
  viewer.value = null;
});
</script>

<template>
  <PDFViewer
    :key="bookId"
    :src="source"
    :theme="viewerTheme"
    :features="features"
    :read-only="true"
    :warn-before-leaving="false"
    class="book-pdf"
    @ready="onReady"
  />
</template>

<style scoped>
.book-pdf {
  display: block;
  width: 100%;
  height: 100%;
  min-height: 0;
  --epdf-accent: var(--ui-primary);
  --epdf-background: var(--ui-bg-muted);
  --epdf-surface: var(--ui-bg);
  --epdf-surface-raised: var(--ui-bg-elevated);
  --epdf-text: var(--ui-text);
  --epdf-text-muted: var(--ui-text-muted);
  --epdf-border: var(--ui-border);
  --epdf-hover: var(--ui-bg-elevated);
  --epdf-canvas: var(--ui-bg-muted);
  --epdf-radius: var(--ui-radius);
  --epdf-font: var(--font-sans);
}
</style>
