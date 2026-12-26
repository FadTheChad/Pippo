<script setup lang="ts">
import type { StageViewState } from "@embedpdf/plugin-stage/contract";
import type { Viewer, ViewerConfig } from "@embedpdf/viewer-vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useColorMode, usePreferredReducedMotion } from "@vueuse/core";
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  ref,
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
const openError = ref("");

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
let stopFailed: (() => void) | undefined;
const workspace = readerState(props.bookId);
const viewKey = `pippo:reading:${props.bookId}`;
let initialized = false;
let stopMotion: (() => void) | undefined;
let stopPage: (() => void) | undefined;
const reduced = usePreferredReducedMotion();
watch(reduced, (preference) => {
  if (initialized)
    viewer.value?.tryGet("stage")?.updateSettings({
      scrollBehavior: preference === "reduce" ? "instant" : "smooth",
    });
});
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
  stage.goToPage(Math.max(0, Math.min(page, stage.getPageCount()) - 1));
  workspace.page = null;
}

function onReady(ready: Viewer) {
  release();
  viewer.value = ready;
  // Section clicks can arrive before the engine has opened the document.
  function initialize() {
    openError.value = "";
    const stage = ready.tryGet("stage");
    if (!stage?.getPageCount() || initialized) return;
    initialized = true;
    stopMotion = stage.onMotionEnded(remember);
    stopPage = stage.onPageChanged((e) => emit("page", e.pageIndex + 1));
    if (reduced.value === "reduce")
      stage.updateSettings({ scrollBehavior: "instant" });
    try {
      const saved: StageViewState | null = JSON.parse(
        localStorage.getItem(viewKey) ?? "null",
      );
      if (saved && Number.isInteger(saved.pageIndex)) {
        // Explicit destinations replace the page and offset, never the zoom.
        const pageIndex = Math.min(
          stage.getPageCount() - 1,
          Math.max(
            0,
            workspace.page === null ? saved.pageIndex : workspace.page - 1,
          ),
        );
        stage.applyViewState({
          ...saved,
          pageIndex,
          scrollBehavior: reduced.value === "reduce" ? "instant" : "smooth",
        });
        if (workspace.page === null) {
          emit("page", pageIndex + 1);
          return;
        }
      }
    } catch {
      /* no saved position */
    }
    goToSection();
  }
  stopOpened = ready.documents.onOpened(initialize);
  stopFailed = ready.documents.onOpenFailed((event) => {
    openError.value = event.error.message || "The PDF could not be opened.";
    release();
  });
  initialize();
}

watch(
  () => props.navigationRequest,
  () => {
    if (initialized && workspace.page !== null) goToSection();
  },
);

function release() {
  remember();
  initialized = false;
  stopMotion?.();
  stopPage?.();
  stopOpened?.();
  stopFailed?.();
  stopOpened = undefined;
  stopFailed = undefined;
  stopPage = undefined;
  stopMotion = undefined;
  viewer.value = null;
}
onBeforeUnmount(release);
</script>

<template>
  <div
    v-if="openError"
    class="flex h-full items-center justify-center overflow-y-auto p-4"
  >
    <UAlert
      title="Could not open this PDF"
      :description="openError"
      color="error"
      variant="subtle"
      :actions="[{label:'Try again',onClick:() => openError = ''}]"
    />
  </div>
  <PDFViewer
    v-else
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
  --epdf-hover: var(--ui-bg-hover);
  --epdf-canvas: var(--ui-bg-muted);
  --epdf-toolbar-surface: var(--ui-bg);
  --epdf-toolbar-active: var(--ui-bg-selected);
  --epdf-toolbar-border: var(--ui-border);
  --epdf-tooltip: var(--ui-bg-inverted);
  --epdf-tooltip-text: var(--ui-text-inverted);
  --epdf-radius: var(--ui-radius);
  --epdf-font: var(--font-sans);
}
</style>
