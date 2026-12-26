import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useModels } from "./useModels";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({ commands: { listModels: vi.fn() } }));

const listModelsMock = vi.mocked(commands.listModels);
type Result = Awaited<ReturnType<typeof commands.listModels>>;

describe("useModels", () => {
  beforeEach(() => {
    listModelsMock.mockReset();
    useModels().invalidate("p");
  });

  it("shares one in-flight request and caches the result", async () => {
    let resolve!: (r: Result) => void;
    listModelsMock.mockReturnValue(new Promise((r) => (resolve = r)));
    const { lists, listModels } = useModels();

    const first = listModels("p");
    const second = listModels("p");
    expect(lists.p?.loading).toBe(true);
    resolve({ status: "ok", data: [{ id: "m", name: null }] });

    expect(await first).toEqual([{ id: "m", name: null }]);
    expect(await second).toEqual([{ id: "m", name: null }]);
    expect(listModelsMock).toHaveBeenCalledTimes(1);
    await listModels("p");
    expect(listModelsMock).toHaveBeenCalledTimes(2);
    expect(lists.p).toMatchObject({ loading: false, loaded: true, error: "" });

    listModelsMock.mockResolvedValue({ status: "ok", data: [] });
    await listModels("p", true);
    expect(listModelsMock).toHaveBeenLastCalledWith("p", true);
    expect(lists.p?.models).toEqual([]);
  });

  it("keeps a working catalog after a refresh rejects and clears the warning on retry", async () => {
    const { lists, listModels } = useModels();
    const data = [{ id: "m", name: null }];
    listModelsMock.mockResolvedValue({ status: "ok", data });
    await listModels("p");
    listModelsMock.mockRejectedValueOnce(new Error("offline"));
    await listModels("p", true);
    expect(lists.p).toMatchObject({
      models: data,
      error: "offline",
      loading: false,
    });
    await listModels("p", true);
    expect(lists.p).toMatchObject({ models: data, error: "" });
  });

  it("records errors and drops responses after invalidate", async () => {
    const { lists, listModels, invalidate } = useModels();
    listModelsMock.mockResolvedValue({
      status: "error",
      error: { kind: "provider", message: "bad key" },
    });
    expect(await listModels("p")).toBeNull();
    expect(lists.p).toMatchObject({ loaded: false, error: "bad key" });

    let resolve!: (r: Result) => void;
    listModelsMock.mockReturnValue(new Promise((r) => (resolve = r)));
    const stale = listModels("p");
    invalidate("p");
    resolve({ status: "ok", data: [{ id: "old", name: null }] });
    await stale;
    expect(lists.p).toBeUndefined();
  });
});
