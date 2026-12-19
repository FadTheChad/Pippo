// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import SettingsAbout from "./SettingsAbout.vue";

vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true }));
vi.mock("@tauri-apps/api/app", () => ({
  getTauriVersion: async () => "2.10.1",
}));
vi.mock("../lib/notify", () => ({ notify: vi.fn(), notifyError: vi.fn() }));
afterEach(() => {
  vi.restoreAllMocks();
});

it("copies the reported engine and runtime without raw user agent data or locale", async () => {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(
    "Mozilla (X11; Linux) AppleWebKit/605.1.15 CustomApp/PrivateName",
  );
  const write = vi
    .spyOn(navigator.clipboard, "writeText")
    .mockResolvedValue(undefined);
  const w = mount(SettingsAbout, {
    global: { stubs: { AppLogo: true, UButton: { template: "<button />" } } },
  });
  await flushPromises();
  await w.get("button").trigger("click");
  const report = write.mock.calls[0][0];
  expect(report).toContain("WebKitGTK");
  expect(report).toContain("AppleWebKit 605.1.15");
  expect(report).toContain("Tauri 2.10.1");
  expect(report).not.toMatch(/PrivateName|Language|Time zone/);
  w.unmount();
});
