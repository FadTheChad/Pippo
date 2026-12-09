<script setup lang="ts">
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useStyleTag, watchDebounced } from "@vueuse/core";
import { computed, onScopeDispose, ref, shallowRef, watch } from "vue";
import {
  commands,
  type NoteDto,
  type PdfOptions,
  type PdfThemeInfo,
} from "../../../bindings";
import { loadThemes, usePdfExport } from "../../../composables/usePdfExport";
import { exportFileName } from "../../../lib/notes";
import { notify, notifyError } from "../../../lib/notify";
import { errorText } from "../../../transport";

const props = defineProps<{ note: NoteDto }>();
const open = defineModel<boolean>("open", { required: true });
const options = usePdfExport();
const themes = shallowRef<PdfThemeInfo[]>([]);
const pages = shallowRef<string[]>([]);
// One stylesheet for every page: per-page copies multiply style recalculation.
const { css: recolor } = useStyleTag("", { id: "pdf-preview-recolor" });
const loading = ref(false);
const saving = ref(false);
const previewError = ref("");
const revision = ref(0);
type Choice<T> = { label: string; value: T };
const typefaces: Choice<PdfOptions["typeface"]>[] = [
  { label: "Book", value: "book" },
  { label: "Classic", value: "classic" },
];
const sizes: Choice<PdfOptions["textSize"]>[] = [
  { label: "Small", value: "small" },
  { label: "Medium", value: "medium" },
  { label: "Large", value: "large" },
];
const papers: Choice<PdfOptions["paper"]>[] = [
  { label: "A4", value: "a4" },
  { label: "Letter", value: "letter" },
];
const segmentUi = {
  item: "flex-1 justify-center py-1.5 has-data-[state=checked]:bg-elevated",
  legend: "mb-2",
};

function svgUrl(svg: string) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

// Preview pages share one layout across themes; the palette arrives as CSS
// variables, so switching themes repaints without asking Rust again.
const palette = computed(() => {
  const theme = themes.value.find((item) => item.value === options.value.theme);
  return {
    ...Object.fromEntries(
      (theme?.colors ?? []).map(({ token, value }) => [
        `--pdf-${token}`,
        value,
      ]),
    ),
    // Page numbers stay laid out in the preview; hiding them is paint-only.
    ...(options.value.pageNumbers ? {} : { "--pdf-folio": "transparent" }),
  };
});
// Options that change the layout; theme and page numbers only repaint.
const layout = computed(() => {
  const { theme: _theme, pageNumbers: _pageNumbers, ...rest } = options.value;
  return JSON.stringify(rest);
});

function queuePreview() {
  revision.value++;
  loading.value = open.value;
  previewError.value = "";
  if (!open.value) pages.value = [];
}

// Invalidate in-flight responses immediately, including during the debounce window.
watch(
  [open, () => props.note.id, () => props.note.updatedAt, layout],
  queuePreview,
  { immediate: true },
);
watch(
  open,
  (isOpen) => {
    if (!isOpen || themes.value.length) return;
    loadThemes().then(
      (items) => {
        themes.value = items;
      },
      (error) => notifyError("Could not load PDF themes", error),
    );
  },
  { immediate: true },
);
watchDebounced(
  revision,
  async (request) => {
    if (!open.value || request !== revision.value) return;
    try {
      const result = await commands.previewNotePdf(props.note.id, {
        ...options.value,
      });
      if (request !== revision.value) return;
      if (result.status === "error") throw result.error;
      recolor.value = result.data.style;
      pages.value = result.data.pages;
    } catch (error) {
      if (request === revision.value) previewError.value = errorText(error);
    } finally {
      if (request === revision.value) loading.value = false;
    }
  },
  { debounce: 80, immediate: true },
);
onScopeDispose(() => {
  revision.value++;
});

async function savePdf() {
  if (saving.value) return;
  saving.value = true;
  const { id, title } = props.note;
  const selected = { ...options.value };
  try {
    const path = await save({
      defaultPath: exportFileName(title, "pdf"),
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (!path) return;
    const result = await commands.exportNotePdf(id, selected, path);
    if (result.status === "error") throw result.error;
    open.value = false;
    notify({
      title: "PDF saved",
      description: path,
      color: "success",
      actions: [
        {
          label: "Show in folder",
          onClick: () =>
            revealItemInDir(path).catch((error) =>
              notifyError("Could not show PDF in folder", error),
            ),
        },
      ],
    });
  } catch (error) {
    notifyError("Could not export PDF", error);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <UModal
    v-model:open="open"
    title="Export as PDF"
    :dismissible="!saving"
    :close="!saving"
    :ui="{ content: 'h-[85vh] sm:max-w-5xl', body: 'grid min-h-0 flex-1 grid-rows-2 overflow-hidden p-0 sm:grid-cols-[minmax(0,1fr)_16rem] sm:grid-rows-1 sm:p-0', footer: 'justify-between' }"
  >
    <template #body>
      <section
        aria-label="PDF preview"
        :aria-busy="loading"
        class="min-h-0 overflow-y-auto bg-muted p-4 sm:p-6"
      >
        <div class="mx-auto grid max-w-[560px] gap-4">
          <UAlert
            v-if="previewError"
            color="error"
            variant="subtle"
            title="Could not load PDF preview"
            :description="previewError"
            :actions="[{ label: 'Try again', onClick: queuePreview }]"
          />
          <USkeleton
            v-if="(loading && !pages.length) || !themes.length"
            class="aspect-[1/1.414] w-full rounded-none motion-reduce:animate-none"
          />
          <div
            v-else
            class="pdf-preview grid gap-4 transition-opacity duration-150 ease-(--ease-soft) motion-reduce:transition-none"
            :class="{ 'opacity-50': loading || previewError }"
            :style="palette"
          >
            <!-- Rust-generated SVG: glyph outlines, shapes and http(s)/mailto links only. -->
            <div
              v-for="(svg, index) in pages"
              :key="index"
              role="img"
              :aria-label="`Page ${index + 1}`"
              class="pdf-page ring-1 ring-default [&>svg]:block [&>svg]:h-auto [&>svg]:w-full"
              v-html="svg"
            />
          </div>
        </div>
      </section>
      <div
        class="min-h-0 overflow-y-auto border-t border-default p-4 sm:border-t-0 sm:border-l"
      >
        <fieldset :disabled="saving" class="grid gap-5">
          <URadioGroup
            v-model="options.theme"
            legend="Theme"
            aria-label="Theme"
            :items="themes"
            variant="card"
            indicator="hidden"
            :ui="{ fieldset: 'grid grid-cols-2 gap-2', legend: 'mb-2', item: 'min-w-0 p-2 has-data-[state=checked]:ring-2 has-data-[state=checked]:ring-primary', wrapper: 'items-start text-start', label: 'w-full', description: 'text-xs text-muted' }"
          >
            <template #label="{ item }"
              ><img
                :src="svgUrl(item.preview)"
                alt=""
                class="mb-1.5 block h-12 w-full rounded-sm object-cover object-top"
              >{{ item.label }}</template
            >
          </URadioGroup>
          <URadioGroup
            v-model="options.typeface"
            legend="Typeface"
            aria-label="Typeface"
            :items="typefaces"
            orientation="horizontal"
            variant="table"
            indicator="hidden"
            :ui="segmentUi"
          />
          <URadioGroup
            v-model="options.textSize"
            legend="Text size"
            aria-label="Text size"
            :items="sizes"
            orientation="horizontal"
            variant="table"
            indicator="hidden"
            :ui="segmentUi"
          />
          <URadioGroup
            v-model="options.paper"
            legend="Paper"
            aria-label="Paper"
            :items="papers"
            orientation="horizontal"
            variant="table"
            indicator="hidden"
            :ui="segmentUi"
          />
          <div class="grid gap-3">
            <USwitch v-model="options.contents" label="Contents" />
            <USwitch v-model="options.bookDetails" label="Book details" />
            <USwitch v-model="options.pageNumbers" label="Page numbers" />
          </div>
        </fieldset>
      </div>
    </template>
    <template #footer>
      <span class="text-sm text-muted" aria-live="polite"
        >{{ pages.length }} {{ pages.length === 1 ? 'page' : 'pages' }}</span
      >
      <div class="flex gap-2">
        <UButton
          color="neutral"
          variant="ghost"
          label="Cancel"
          :disabled="saving"
          @click="open = false"
        />
        <UButton
          label="Save PDF"
          :loading="saving"
          :disabled="loading || !!previewError || !pages.length"
          @click="savePdf"
        />
      </div>
    </template>
  </UModal>
</template>

<style scoped>
/* Off-screen pages skip style and paint until scrolled near, so a theme
   switch only repaints what is visible. Colours switch at once: animating
   fills on every glyph costs more than it is worth. */
.pdf-page {
  content-visibility: auto;
  contain-intrinsic-size: auto 792px;
}
</style>
