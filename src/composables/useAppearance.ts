import { createGlobalState, useStorage } from "@vueuse/core";
import { watchEffect } from "vue";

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
  watchEffect(() => {
    document.documentElement.dataset.theme = themes.some(
      (item) => item.value === theme.value,
    )
      ? theme.value
      : "paper";
  });
  return { theme };
});
