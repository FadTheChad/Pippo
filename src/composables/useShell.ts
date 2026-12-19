import { useMediaQuery } from "@vueuse/core";
import { ref } from "vue";

const paletteOpen = ref(false);
const sidebarOpen = ref(false);
const sidebarCollapsed = ref(false);
const isDesktop = useMediaQuery("(min-width: 1024px)");

function openPalette() {
  sidebarOpen.value = false;
  paletteOpen.value = true;
}

function toggleSidebar() {
  if (isDesktop.value) sidebarCollapsed.value = !sidebarCollapsed.value;
  else sidebarOpen.value = !sidebarOpen.value;
}

export function useShell() {
  return {
    paletteOpen,
    openPalette,
    sidebarOpen,
    sidebarCollapsed,
    isDesktop,
    toggleSidebar,
  };
}
