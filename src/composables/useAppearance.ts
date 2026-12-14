import { createGlobalState, useStorage } from "@vueuse/core";
import { watch, watchEffect } from "vue";

export const themes = [
  {
    value: "paper",
    label: "Paper",
    description: "Parchment & ochre",
  },
  {
    value: "ocean",
    label: "Ocean",
    description: "Sea mist & weathered blue",
  },
  {
    value: "forest",
    label: "Forest",
    description: "Linen & moss",
  },
  {
    value: "retro",
    label: "Retro",
    description: "Midnight blue & cassette pink",
  },
  {
    value: "carbon",
    label: "Carbon",
    description: "Black glass & electric cyan",
  },
];

export const useAppearance = createGlobalState(() => {
  const theme = useStorage("pippo-theme", "paper");
  watch(
    theme,
    (_, __, cleanup) => {
      const root = document.documentElement;
      root.classList.add("theme-changing");
      const t = setTimeout(() => root.classList.remove("theme-changing"), 220);
      cleanup(() => clearTimeout(t));
    },
    { flush: "sync" },
  );
  watchEffect(() => {
    document.documentElement.dataset.theme = themes.some(
      (item) => item.value === theme.value,
    )
      ? theme.value
      : "paper";
  });
  return { theme };
});
