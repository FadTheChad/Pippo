import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ref } from "vue";

export const isMac =
  typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent);

const maximized = ref(false);
const fullscreen = ref(false);
let started = false;

export function useWindowState() {
  const tauri = isTauri();
  if (tauri && !started) {
    started = true;
    const win = getCurrentWindow();
    const sync = async () => {
      [maximized.value, fullscreen.value] = await Promise.all([
        win.isMaximized(),
        win.isFullscreen(),
      ]);
    };
    void sync();
    void win.onResized(sync);
  }
  return { isTauri: tauri, isMac, maximized, fullscreen };
}
