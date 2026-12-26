import { expect, it, vi } from "vitest";
import { ref } from "vue";
import { commands } from "../bindings";
import { defaultModel } from "./modelState";
import { useChatModel } from "./useChatModel";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({ commands: { setDefaultModel: vi.fn() } }));
vi.mock("./useProviders", () => ({
  useProviders: () => ({ providers: ref([{ id: "p" }]) }),
}));
vi.mock("../lib/notify", () => ({ notifyError: vi.fn() }));
it("blocks submit between choosing a model and its IPC acknowledgement", async () => {
  defaultModel.value = { providerId: "p", model: "A" };
  let ack!: () => void;
  vi.mocked(commands.setDefaultModel).mockImplementation(
    () =>
      new Promise((resolve) => {
        ack = () => resolve({ status: "ok", data: null });
      }),
  );
  const session = useChatModel(null);
  const selected = session.pick({ providerId: "p", model: "B" });
  expect(session.usable.value).toBe(false);
  ack();
  await selected;
  expect(session.usable.value).toBe(true);
  expect(session.model.value?.model).toBe("B");
});

it("keeps the previous selection on a rejected pick and allows retry", async () => {
  defaultModel.value = { providerId: "p", model: "previous" };
  const session = useChatModel(null);
  const model = { providerId: "p", model: "manual-id" };
  vi.mocked(commands.setDefaultModel)
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ status: "ok", data: null });
  expect(await session.pick(model)).toBe(false);
  expect(session.pickError.value).toContain("offline");
  expect(session.model.value?.model).toBe("previous");
  expect(session.usable.value).toBe(true);
  expect(await session.pick(model)).toBe(true);
  expect(session.pickError.value).toBe("");
  expect(session.model.value).toEqual(model);
});
