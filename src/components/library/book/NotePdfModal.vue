<script setup lang="ts">
import {
  useElementSize,
  useEventListener,
  useMediaQuery,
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
import {
  preventImeDismiss,
  useDialogFocus,
} from "../../../composables/useShell";
import { exported } from "../../../lib/export";
import { errorText } from "../../../transport";

const props = defineProps<{ note: NoteDto }>();
const open = defineModel<boolean>("open", { required: true });
const options = usePdfExport();
const themes = shallowRef<PdfThemeInfo[]>([]);
const { preview, loading, previewError, queuePreview, contents } =
  usePdfPreview(open, () => props.note, options);
const pages = computed(() => preview.value?.pages ?? []);
// One stylesheet for every page: per-page copies multiply style recalculation.
useStyleTag(
  computed(() => preview.value?.style ?? ""),
  { id: "pdf-preview-recolor" },
);
const saving = ref(false);
const saveError = ref("");
const restoreFocus = useDialogFocus(() => open.value);
const wide = useMediaQuery("(min-width: 900px)");
const settingsVisible = ref(wide.value);
watch(wide, (visible) => {
  settingsVisible.value = visible;
});
const themeError = ref("");
const motion = usePreferredReducedMotion();
const scrollArea = useTemplateRef<{
  $el: HTMLElement;
  virtualizer: { measure(): void };
}>("scrollArea");
const viewport = computed(() => scrollArea.value?.$el);
const { width } = useElementSize(viewport);
const pageGap = 16;
// Actual size is CSS inches, not the current zoom of the book reader. Use the
// rendered paper until the new layout arrives so pending choices don't move it.
const paperWidth = computed(() =>
  preview.value?.paper === "letter" ? 8.5 * 96 : (210 * 96) / 25.4,
);
const zoom = ref<number | null>(null);
const pageWidth = computed(() =>
  zoom.value === null ? width.value : (paperWidth.value * zoom.value) / 100,
);
const pageHeight = computed(
  () =>
    pageWidth.value *
    (preview.value?.paper === "letter" ? 11 / 8.5 : 297 / 210),
);
const pageStride = computed(() => pageHeight.value + pageGap);
const percent = computed(
  () => zoom.value ?? Math.round((100 * pageWidth.value) / paperWidth.value),
);
const page = ref(1);
function changeZoom(step: number) {
  zoom.value = Math.min(300, Math.max(25, percent.value + step));
}
function readPage() {
  const el = viewport.value;
  if (!el || !pageHeight.value) return;
  const stride = pageStride.value;
  if (
    el.scrollHeight > el.clientHeight &&
    el.scrollTop + el.clientHeight >= el.scrollHeight - 1
  ) {
    page.value = pages.value.length;
    return;
  }
  const middle = el.scrollTop + Math.min(el.clientHeight / 2, stride / 2);
  page.value = Math.max(
    1,
    Math.min(pages.value.length, 1 + Math.floor(middle / stride)),
  );
}
useEventListener(viewport, "scroll", readPage, { passive: true });
function goToPage(number: number) {
  const el = viewport.value;
  if (!el || !Number.isInteger(number)) return;
  page.value = Math.min(pages.value.length, Math.max(1, number));
  el.scrollTop = (page.value - 1) * pageStride.value;
}
function selectPageNumber(event: Event) {
  (event.target as HTMLInputElement).select();
}
function jump(event: Event) {
  if (
    event instanceof KeyboardEvent &&
    (event.isComposing || event.keyCode === 229)
  )
    return;
  const input = event.target as HTMLInputElement;
  if (input.value.trim()) goToPage(Number(input.value));
  input.value = String(page.value);
}
watch([open, () => props.note.id], () => {
  page.value = 1;
  zoom.value = null;
  saveError.value = "";
});
watch(
  () => pages.value.length,
  (count) => {
    page.value = Math.max(1, Math.min(page.value, count));
  },
);
watch(pageHeight, async (height, previous) => {
  const area = scrollArea.value;
  if (!area || !height) return;
  const position = previous
    ? area.$el.scrollTop / (previous + pageGap)
    : page.value - 1;
  await nextTick();
  if (area !== scrollArea.value) return;
  area.virtualizer.measure();
  await nextTick();
  if (area !== scrollArea.value || height !== pageHeight.value) return;
  area.$el.scrollTop = position * pageStride.value;
  readPage();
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
const previewControl = {
  color: "neutral",
  variant: "ghost",
  size: "xs",
  class: "compact-action",
} as const;
const segmentUi = {
  item: "min-h-8 flex-1 justify-center px-2 py-1.5 has-data-[state=checked]:bg-selected",
  legend: "mb-2",
};

const themeCards = computed(() =>
  themes.value.map(({ value, label, description, preview }) => ({
    value,
    label,
    description,
    preview: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(preview)}`,
  })),
);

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

const canSave = computed(
  () =>
    !loading.value &&
    !previewError.value &&
    !!themes.value.length &&
    !!pages.value.length,
);
async function savePdf() {
  if (saving.value || !canSave.value) return;
  saveError.value = "";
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
    saveError.value = errorText(error);
    if (!wide.value) settingsVisible.value = false;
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
    :content="{ onCloseAutoFocus: restoreFocus, onEscapeKeyDown: preventImeDismiss }"
    :ui="{
      content: 'h-[min(56rem,calc(100dvh-2rem))] sm:max-h-[calc(100dvh-2rem)] sm:max-w-6xl',
      header: 'shrink-0 gap-4 py-2',
      close: 'top-2',
      body: 'relative flex min-h-0 min-w-0 overflow-hidden p-0 sm:p-0',
      footer: 'shrink-0 justify-between py-3',
    }"
  >
    <template #actions>
      <UButton
        color="neutral"
        variant="ghost"
        size="sm"
        icon="i-lucide-sliders-horizontal"
        label="Settings"
        :aria-expanded="settingsVisible"
        :disabled="saving"
        :class="{ 'bg-selected text-highlighted': settingsVisible }"
        @click="settingsVisible = !settingsVisible"
      />
    </template>
    <template #body>
      <section
        aria-label="PDF preview"
        :aria-busy="loading"
        class="flex min-h-0 min-w-0 flex-1 flex-col bg-muted"
        :class="{ 'max-sm:invisible': settingsVisible }"
      >
        <div
          v-if="pages.length && themes.length"
          class="flex shrink-0 flex-wrap items-center justify-between gap-1 border-b border-default bg-default px-2 py-1.5 text-sm tabular-nums"
        >
          <div class="flex items-center gap-1">
            <UButton
              v-bind="previewControl"
              icon="i-lucide-chevron-left"
              aria-label="Previous page"
              title="Previous page"
              :disabled="page === 1"
              @click="goToPage(page - 1)"
            />
            <UInput
              aria-label="Page number"
              inputmode="numeric"
              size="xs"
              :model-value="page"
              class="w-12"
              :ui="{ base: 'px-1 text-center' }"
              @focus="selectPageNumber"
              @change="jump"
              @keydown.enter="jump"
            />
            <span class="text-muted">/ {{ pages.length }}</span>
            <UButton
              v-bind="previewControl"
              icon="i-lucide-chevron-right"
              aria-label="Next page"
              title="Next page"
              :disabled="page === pages.length"
              @click="goToPage(page + 1)"
            />
          </div>
          <div class="flex items-center gap-0.5">
            <UButton
              v-bind="previewControl"
              icon="i-lucide-minus"
              aria-label="Zoom out"
              title="Zoom out"
              :disabled="percent <= 25"
              @click="changeZoom(-10)"
            />
            <UButton
              :label="`${percent}%`"
              aria-label="Actual size"
              title="Actual size (100%)"
              size="sm"
              color="neutral"
              variant="ghost"
              class="min-w-14 justify-center"
              :aria-pressed="zoom === 100"
              @click="zoom = 100"
            />
            <UButton
              v-bind="previewControl"
              icon="i-lucide-plus"
              aria-label="Zoom in"
              title="Zoom in"
              :disabled="percent >= 300"
              @click="changeZoom(10)"
            />
            <UButton
              label="Fit width"
              size="sm"
              color="neutral"
              variant="ghost"
              :aria-pressed="zoom === null"
              :class="{ 'bg-selected text-highlighted': zoom === null }"
              @click="zoom = null"
            />
          </div>
        </div>
        <div
          class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3 md:p-4"
        >
          <UAlert
            v-if="saveError && canSave"
            color="error"
            variant="subtle"
            title="Could not save PDF"
            :description="saveError"
            :ui="{ description: 'max-h-20 overflow-y-auto wrap-anywhere' }"
            :actions="[{label:'Try again',onClick:savePdf}]"
          />
          <UAlert
            v-if="themeError"
            color="error"
            variant="subtle"
            :ui="{ description: 'max-h-20 overflow-y-auto wrap-anywhere' }"
            title="Could not load PDF themes"
            :description="themeError"
            :actions="[{label:'Retry',onClick:fetchThemes}]"
          />
          <UAlert
            v-if="previewError && !themeError"
            color="error"
            variant="subtle"
            :ui="{ description: 'max-h-20 overflow-y-auto wrap-anywhere' }"
            title="Could not load PDF preview"
            :description="previewError"
            :actions="[{ label: 'Try again', onClick: queuePreview }]"
          />
          <USkeleton
            v-if="!themeError && ((loading && !pages.length) || !themes.length)"
            class="min-h-0 w-full flex-1 rounded-none motion-reduce:animate-none"
          />
          <UScrollArea
            v-else-if="themes.length && pages.length"
            ref="scrollArea"
            v-slot="{item,index}"
            :items="pages"
            :virtualize="{ estimateSize: pageHeight || 792, skipMeasurement: true, gap: pageGap, overscan: 1 }"
            class="pdf-preview min-h-0 flex-1 overflow-x-auto overscroll-contain [scrollbar-gutter:stable]"
            tabindex="0"
            aria-label="Preview pages"
            :class="{ 'opacity-50': previewError }"
          >
            <div
              role="img"
              :aria-label="`Page ${index + 1}`"
              class="relative mx-auto ring-1 ring-default"
              :style="{ width: pageWidth ? `${pageWidth}px` : '100%' }"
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
        v-show="settingsVisible"
        class="order-first min-h-0 w-full shrink-0 overflow-y-auto overscroll-contain border-r border-default bg-default p-3 max-sm:absolute max-sm:inset-0 sm:w-64 lg:w-72 lg:p-4"
      >
        <fieldset :disabled="saving" class="grid min-w-0 gap-4">
          <URadioGroup
            v-model="options.theme"
            legend="Theme"
            aria-label="Theme"
            :items="themeCards"
            variant="card"
            indicator="hidden"
            :ui="{ fieldset: 'grid min-w-0 grid-cols-2 gap-2', legend: 'mb-2', item: 'min-w-0 p-2 has-data-[state=checked]:bg-selected has-data-[state=checked]:border-primary has-data-[state=checked]:ring-1 has-data-[state=checked]:ring-primary', wrapper: 'items-start text-start', label: 'w-full', description: 'text-xs text-muted' }"
          >
            <template #label="{ item }"
              ><img
                :src="item.preview"
                alt=""
                class="mb-1.5 block h-12 w-full rounded-sm object-cover object-top [@media(max-height:600px)]:h-8"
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
            <USwitch
              v-model="contents"
              :disabled="!preview?.hasContents"
              label="Contents"
              :description="preview && !preview.hasContents ? 'Requires at least two headings.' : undefined"
            />
            <USwitch v-model="options.bookDetails" label="Book details" />
            <USwitch v-model="options.pageNumbers" label="Page numbers" />
          </div>
        </fieldset>
      </div>
    </template>
    <template #footer>
      <span class="text-sm text-muted" aria-live="polite">{{
        loading ? 'Updating preview…' : pages.length ? `${pages.length} ${pages.length === 1 ? 'page' : 'pages'}` : 'Preview unavailable'
      }}</span>
      <div class="flex gap-2">
        <UButton
          color="neutral"
          variant="ghost"
          label="Cancel"
          class="min-h-9"
          :disabled="saving"
          @click="open = false"
        />
        <UButton
          label="Save PDF"
          class="min-h-9"
          :loading="saving"
          :disabled="!canSave"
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
    transition: opacity var(--motion-normal) var(--ease-soft);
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
