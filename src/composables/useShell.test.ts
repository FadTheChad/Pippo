// @vitest-environment happy-dom
import { afterEach, expect, it } from "vitest";
import { effectScope, nextTick } from "vue";
import { useSettings } from "./useSettings";
import { useDialogFocus, useShell } from "./useShell";

const { paletteOpen, openPalette, sidebarOpen } = useShell();
const { settingsOpen, openProviderSettings, settingsSection } = useSettings();

afterEach(() => {
  settingsOpen.value = false;
  settingsSection.value = "general";
  paletteOpen.value = false;
  sidebarOpen.value = false;
  document.body.replaceChildren();
});

it("restores the original launcher only after leaving both search and Settings", async () => {
  const scope = effectScope();
  const restore = scope.run(() =>
    useDialogFocus(() => paletteOpen.value || settingsOpen.value),
  );
  if (!restore) throw new Error("inactive test scope");
  const launcher = document.createElement("button");
  const search = document.createElement("input");
  document.body.append(launcher, search);
  try {
    launcher.focus();
    openPalette();
    await nextTick();
    search.focus();
    openProviderSettings();
    search.remove();
    await restore(new Event("close"));
    expect(paletteOpen.value).toBe(false);
    expect(settingsSection.value).toBe("providers");
    expect(document.activeElement).not.toBe(launcher);
    settingsOpen.value = false;
    await restore(new Event("close"));
    expect(document.activeElement).toBe(launcher);
  } finally {
    scope.stop();
  }
});

it("can return to the replacement for a setup action that no longer exists", async () => {
  const scope = effectScope();
  const picker = document.createElement("button");
  const launcher = document.createElement("button");
  const restore = scope.run(() =>
    useDialogFocus(
      () => settingsOpen.value,
      () => picker,
    ),
  );
  if (!restore) throw new Error("inactive test scope");
  try {
    document.body.append(launcher);
    launcher.focus();
    openProviderSettings();
    await nextTick();
    launcher.replaceWith(picker);
    settingsOpen.value = false;
    await restore(new Event("close"));
    expect(document.activeElement).toBe(picker);
  } finally {
    scope.stop();
  }
});

it("does not steal focus from a newly opened page", async () => {
  const scope = effectScope();
  const restore = scope.run(() => useDialogFocus(() => paletteOpen.value));
  if (!restore) throw new Error("inactive test scope");
  const launcher = document.createElement("button");
  const prompt = document.createElement("textarea");
  document.body.append(launcher, prompt);
  try {
    launcher.focus();
    openPalette();
    await nextTick();
    paletteOpen.value = false;
    prompt.focus();
    await restore(new Event("close"));
    expect(document.activeElement).toBe(prompt);
  } finally {
    scope.stop();
  }
});
