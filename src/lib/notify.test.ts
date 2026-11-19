import { describe, expect, it, vi } from "vitest";
import { installNotifier, notify, notifyError } from "./notify";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({ commands: {} }));

describe("notify", () => {
  it("warns instead of throwing before a toaster is installed", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    notify({ title: "early" });
    expect(warn).toHaveBeenCalledOnce();
    warn.mockRestore();
  });

  it("formats backend errors through the installed toaster", () => {
    const add = vi.fn();
    installNotifier({ add } as unknown as Parameters<
      typeof installNotifier
    >[0]);
    notifyError("Could not delete", { kind: "database", message: "locked" });
    expect(add).toHaveBeenCalledWith({
      title: "Could not delete",
      description: "locked",
      color: "error",
    });
  });
});
