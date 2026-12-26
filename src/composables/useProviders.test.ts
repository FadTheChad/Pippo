import { expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useProviders } from "./useProviders";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({ commands: { listProviders: vi.fn() } }));

it("allows retry after an invocation failure and retains providers if a later refresh fails", async () => {
  const provider = {
    id: "one",
    kind: "ollama",
    name: "Local",
    baseUrl: null,
    hasApiKey: false,
  } as const;
  vi.mocked(commands.listProviders)
    .mockRejectedValueOnce(new Error("Unavailable"))
    .mockResolvedValueOnce({ status: "ok", data: [provider] })
    .mockResolvedValueOnce({
      status: "error",
      error: { kind: "database", message: "Locked" },
    });
  const { providers, loaded, loading, loadError, load } = useProviders();
  const pending = load();
  expect(loading.value).toBe(true);
  await pending;
  expect(loading.value).toBe(false);
  expect(loadError.value).toBe("Unavailable");
  expect(loaded.value).toBe(false);
  await load();
  expect(providers.value).toEqual([provider]);
  expect(loadError.value).toBe("");
  await load();
  expect(loadError.value).toBe("Locked");
  expect(loaded.value).toBe(true);
  expect(providers.value).toEqual([provider]);
});
