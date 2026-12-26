import { createGlobalState, useStorage, useTimeoutFn } from "@vueuse/core";
import {
  computed,
  onScopeDispose,
  type Ref,
  ref,
  shallowRef,
  watch,
  watchEffect,
} from "vue";
import {
  commands,
  type NoteDto,
  type PdfOptions,
  type PdfPreview,
  type PdfThemeInfo,
} from "../bindings";
import { errorText } from "../transport";

let themeRequest: Promise<PdfThemeInfo[]> | undefined;
export function loadThemes() {
  themeRequest ??= commands
    .notePdfThemes()
    .then((result) => {
      if (result.status === "error") throw result.error;
      return result.data;
    })
    .catch((error) => {
      themeRequest = undefined;
      throw error;
    });
  return themeRequest;
}

// Only the latest layout may wait behind an active typeset. Never enqueue
// superseded requests on Rust's renderer, even when changes span debounce windows.
export function usePdfPreview(
  open: Ref<boolean>,
  note: () => NoteDto,
  options: Ref<PdfOptions>,
) {
  const preview = shallowRef<
    PdfPreview & { id: string; revision: number; paper: PdfOptions["paper"] }
  >();
  const loading = ref(false);
  const previewError = ref("");
  let revision = 0;
  let active = false;
  let pending = false;
  const debounce = useTimeoutFn(render, 80, { immediate: false });

  async function render() {
    if (active) {
      pending = true;
      return;
    }
    active = true;
    const request = revision;
    const { id } = note();
    const selected = { ...options.value };
    try {
      const result = await commands.previewNotePdf(id, selected);
      if (request !== revision) return;
      if (result.status === "error") throw result.error;
      preview.value = {
        ...result.data,
        id,
        revision: request,
        paper: selected.paper,
      };
    } catch (error) {
      if (request === revision) previewError.value = errorText(error);
    } finally {
      active = false;
      if (request === revision) loading.value = false;
      if (pending) {
        pending = false;
        void render();
      }
    }
  }

  function cancelPending() {
    revision++;
    pending = false;
    debounce.stop();
  }
  function queuePreview() {
    cancelPending();
    previewError.value = "";
    loading.value = open.value;
    if (!open.value || preview.value?.id !== note().id)
      preview.value = undefined;
    if (open.value) debounce.start();
  }
  // Theme and page numbers are paint-only. Invalidate stale responses before
  // the debounce timer starts, and drop both queued and timed work on close.
  watch(
    [
      open,
      () => note().id,
      () => note().updatedAt,
      () => options.value.typeface,
      () => options.value.textSize,
      () => options.value.paper,
      () => options.value.contents,
      () => options.value.bookDetails,
    ],
    queuePreview,
    { immediate: true },
  );
  onScopeDispose(cancelPending);
  // Contents is a document-specific capability, not a preference reset.
  // A short note must not switch it off for the next eligible note.
  const contents = computed({
    get: () => !!preview.value?.hasContents && options.value.contents,
    set: (enabled: boolean) => {
      if (preview.value?.hasContents) options.value.contents = enabled;
    },
  });
  return { preview, loading, previewError, queuePreview, contents };
}

export const usePdfExport = createGlobalState(() => {
  const region = new Intl.Locale(navigator.language).region;
  const defaults: PdfOptions = {
    theme: "sepia",
    typeface: "book",
    textSize: "medium",
    paper:
      region && ["US", "CA", "MX", "PH"].includes(region) ? "letter" : "a4",
    contents: true,
    bookDetails: true,
    pageNumbers: true,
  };
  const options = useStorage<PdfOptions>(
    "pippo:pdf-export",
    { ...defaults },
    localStorage,
    { mergeDefaults: true },
  );

  // Repair just the invalid fields; keep the rest of the reader's choices.
  watchEffect(() => {
    const value = options.value;
    if (!value || typeof value !== "object" || Array.isArray(value)) {
      options.value = { ...defaults };
      return;
    }
    if (!["sepia", "paper", "sage", "dusk", "night"].includes(value.theme))
      value.theme = defaults.theme;
    if (!["book", "classic"].includes(value.typeface))
      value.typeface = defaults.typeface;
    if (!["small", "medium", "large"].includes(value.textSize))
      value.textSize = defaults.textSize;
    if (!["a4", "letter"].includes(value.paper)) value.paper = defaults.paper;
    for (const key of ["contents", "bookDetails", "pageNumbers"] as const) {
      if (typeof value[key] !== "boolean") value[key] = defaults[key];
    }
  });
  return options;
});
