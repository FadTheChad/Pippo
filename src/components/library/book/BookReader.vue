<script setup lang="ts">
import type { StageViewState } from "@embedpdf/plugin-stage/contract";
import type { Viewer, ViewerConfig } from "@embedpdf/viewer-vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useColorMode, usePreferredReducedMotion } from "@vueuse/core";
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  shallowRef,
  watch,
} from "vue";
import type { SectionDto } from "../../../bindings";
import { readerState } from "../../../composables/useStudyState";

const props = defineProps<{
  bookId: string;
  pdfPath: string;
  section?: SectionDto | null;
  navigationRequest: number;
}>();
const emit = defineEmits<{ page: [number: number] }>();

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
// The pages are local: there's no network transfer to justify PNG encoding
// each freshly rendered page or tile. EmbedPDF bounds its raster cache by bytes.
const plugins = { render: { format: "bmp" } } satisfies ViewerConfig["plugins"];
const viewer = shallowRef<Viewer | null>(null);
let stopOpened: (() => void) | undefined;
const workspace = readerState(props.bookId);
const viewKey = `pippo:reading:${props.bookId}`;
let initialized = false;
let stopMotion: (() => void) | undefined;
let stopPage: (() => void) | undefined;
const reduced = usePreferredReducedMotion();
function remember() {
  const stage = viewer.value?.tryGet("stage");
  if (initialized && stage) {
    try {
      localStorage.setItem(viewKey, JSON.stringify(stage.getViewState()));
    } catch {
      /* storage unavailable */
    }
  }
}

function goToSection() {
  const stage = viewer.value?.tryGet("stage");
  if (!stage) return;
  const page = workspace.page ?? props.section?.startPage ?? 1;
  stage.goToPage(Math.max(0, page - 1));
  workspace.page = null;
}

function onReady(ready: Viewer) {
  stopOpened?.();
  viewer.value = ready;
  // Section clicks can arrive before the engine has opened the document.
  function initialize() {
    const stage = ready.tryGet("stage");
    if (!stage?.getPageCount() || initialized) return;
    initialized = true;
    stopMotion = stage.onMotionEnded(remember);
    stopPage = stage.onPageChanged((e) => emit("page", e.pageIndex + 1));
    if (reduced.value === "reduce")
      stage.updateSettings({ scrollBehavior: "instant" });
    if (workspace.page === null) {
      try {
        const saved: StageViewState | null = JSON.parse(
          localStorage.getItem(viewKey) ?? "null",
        );
        if (saved && Number.isInteger(saved.pageIndex)) {
          stage.applyViewState(
            reduced.value === "reduce"
              ? { ...saved, scrollBehavior: "instant" }
              : saved,
          );
          return;
        }
      } catch {
        /* no saved position */
      }
    }
    goToSection();
  }
  stopOpened = ready.documents.onOpened(initialize);
  initialize();
}

watch(
  () => props.navigationRequest,
  () => {
    if (initialized && workspace.page !== null) goToSection();
  },
);

onBeforeUnmount(() => {
  remember();
  stopMotion?.();
  stopPage?.();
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
    :plugins="plugins"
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
