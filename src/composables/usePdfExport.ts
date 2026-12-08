import { createGlobalState, useStorage } from "@vueuse/core";
import { watchEffect } from "vue";
import { commands, type PdfOptions, type PdfThemeInfo } from "../bindings";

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
