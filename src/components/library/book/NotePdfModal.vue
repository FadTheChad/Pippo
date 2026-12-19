<script setup lang="ts">
import {
  useElementSize,
  usePreferredReducedMotion,
  useStyleTag,
} from "@vueuse/core";
import {
  computed,
  nextTick,
  ref,
  shallowRef,
  useTemplateRef,
  watch,
} from "vue";
import {
  commands,
  type NoteDto,
  type PdfOptions,
  type PdfThemeInfo,
} from "../../../bindings";
import {
  loadThemes,
  usePdfExport,
  usePdfPreview,
} from "../../../composables/usePdfExport";
import { exported } from "../../../lib/export";
import { notifyError } from "../../../lib/notify";
import { errorText } from "../../../transport";

const props = defineProps<{ note: NoteDto }>();
const open = defineModel<boolean>("open", { required: true });
const options = usePdfExport();
const themes = shallowRef<PdfThemeInfo[]>([]);
const { preview, loading, previewError, queuePreview } = usePdfPreview(
  open,
  () => props.note,
  options,
);
const pages = computed(() => preview.value?.pages ?? []);
// One stylesheet for every page: per-page copies multiply style recalculation.
useStyleTag(
  computed(() => preview.value?.style ?? ""),
  { id: "pdf-preview-recolor" },
);
const saving = ref(false);
const themeError = ref("");
const motion = usePreferredReducedMotion();
const scrollArea = useTemplateRef<{
  $el: HTMLElement;
  virtualizer: { measure(): void };
}>("scrollArea");
const { width } = useElementSize(computed(() => scrollArea.value?.$el));
const pageGap = 16;
// All pages in a layout have the same aspect ratio. Use the rendered paper,
// not a pending choice, so the old pages don't move while the new ones load.
const pageHeight = computed(
  () =>
    width.value * (preview.value?.paper === "letter" ? 11 / 8.5 : 297 / 210),
);
watch(pageHeight, async (height, previous) => {
  const area = scrollArea.value;
  if (!area || !height) return;
  const position = area.$el.scrollTop / (previous + pageGap);
  await nextTick();
  if (area !== scrollArea.value) return;
  area.virtualizer.measure();
  await nextTick();
  // The browser clamps the offset if the new layout has fewer pages.
  if (area === scrollArea.value)
    area.$el.scrollTop = position * (height + pageGap);
});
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
const paintKey = computed(
  () =>
    `${preview.value?.revision}:${options.value.theme}:${options.value.pageNumbers}`,
);

function fetchThemes() {
  if (!open.value || themes.value.length) return;
  themeError.value = "";
  loadThemes().then(
    (items) => {
      themes.value = items;
    },
    (error) => {
      themeError.value = errorText(error);
    },
  );
}
watch(open, fetchThemes, { immediate: true });

async function savePdf() {
  if (saving.value) return;
  saving.value = true;
  const { id } = props.note;
  const selected = { ...options.value };
  try {
    const result = await commands.exportNotePdf(id, selected);
    if (result.status === "error") throw result.error;
    if (!result.data) return;
    open.value = false;
    exported("PDF saved", result.data);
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
        class="min-h-0 overflow-hidden bg-muted p-4 sm:p-6"
      >
        <div class="mx-auto flex h-full max-w-[560px] flex-col gap-4">
          <UAlert
            v-if="themeError"
            title="Could not load PDF themes"
            :description="themeError"
            :actions="[{label:'Retry',onClick:fetchThemes}]"
          />
          <UAlert
            v-if="previewError"
            color="error"
            variant="subtle"
            title="Could not load PDF preview"
            :description="previewError"
            :actions="[{ label: 'Try again', onClick: queuePreview }]"
          />
          <USkeleton
            v-if="!themeError && ((loading && !pages.length) || !themes.length)"
            class="aspect-[1/1.414] w-full rounded-none motion-reduce:animate-none"
          />
          <UScrollArea
            v-else-if="themes.length && pages.length"
            ref="scrollArea"
            v-slot="{item,index}"
            :items="pages"
            :virtualize="{ estimateSize: pageHeight || 792, skipMeasurement: true, gap: pageGap, overscan: 1 }"
            class="pdf-preview min-h-0 flex-1"
            :class="{ 'opacity-50': previewError }"
          >
            <div
              role="img"
              :aria-label="`Page ${index + 1}`"
              class="relative ring-1 ring-default"
            >
              <!-- Crossfade whole visible pages, never individual glyphs. Keep
                   the old palette on the outgoing layer until it disappears. -->
              <Transition name="pdf-page" :css="motion !== 'reduce'">
                <div
                  :key="motion === 'reduce' ? index : paintKey"
                  class="w-full [&>svg]:block [&>svg]:h-auto [&>svg]:w-full"
                  :style="palette"
                  v-html="item"
                />
              </Transition>
            </div>
          </UScrollArea>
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
          :disabled="loading || !!previewError || !themes.length || !pages.length"
          @click="savePdf"
        />
      </div>
    </template>
  </UModal>
</template>

<style scoped>
@media (prefers-reduced-motion: no-preference) {
  .pdf-page-enter-active,
  .pdf-page-leave-active {
    transition: opacity 160ms var(--ease-soft);
  }
  .pdf-page-leave-active {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .pdf-page-enter-from,
  .pdf-page-leave-to {
    opacity: 0;
  }
}
</style>
