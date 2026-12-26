// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, expect, it, vi } from "vitest";
import SettingsAbout from "./SettingsAbout.vue";

vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true }));
vi.mock("@tauri-apps/api/app", () => ({
  getTauriVersion: async () => "2.10.1",
}));
const stubs = {
  AppLogo: true,
  UCollapsible: { template: '<div><slot /><slot name="content" /></div>' },
  UButton: {
    props: ["label"],
    template: `<button :aria-label="label">{{label}}</button>`,
  },
};

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it("copies the reported engine and runtime without raw user agent data or locale", async () => {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(
    "Mozilla (X11; Linux) AppleWebKit/605.1.15 CustomApp/PrivateName",
  );
  const write = vi
    .spyOn(navigator.clipboard, "writeText")
    .mockResolvedValue(undefined);
  const w = mount(SettingsAbout, {
    global: { stubs },
  });
  await flushPromises();
  await w.get('[aria-label="Copy diagnostics"]').trigger("click");
  const report = write.mock.calls[0][0];
  expect(report).toContain("WebKitGTK");
  expect(report).toContain("AppleWebKit 605.1.15");
  expect(report).toContain("Tauri 2.10.1");
  expect(report).not.toMatch(/PrivateName|Language|Time zone/);
  w.unmount();
});

it("keeps a manual recovery path after clipboard failure and clears it on retry", async () => {
  vi.useFakeTimers();
  vi.spyOn(navigator.clipboard, "writeText")
    .mockRejectedValueOnce(new Error("denied"))
    .mockResolvedValueOnce(undefined);
  const w = mount(SettingsAbout, {
    global: { stubs },
  });
  try {
    const button = w.get('[aria-label="Copy diagnostics"]');
    await button.trigger("click");
    await vi.advanceTimersByTimeAsync(10000);
    expect(w.get('[role="alert"]').text()).toContain("copy them manually");
    await button.trigger("click");
    await vi.advanceTimersByTimeAsync(0);
    expect(w.find('[role="alert"]').exists()).toBe(false);
    expect(button.text()).toBe("Diagnostics copied");
    await vi.advanceTimersByTimeAsync(3000);
    expect(button.text()).toBe("Copy diagnostics");
  } finally {
    w.unmount();
  }
});
