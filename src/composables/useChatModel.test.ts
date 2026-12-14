import { expect, it, vi } from "vitest";
import { ref } from "vue";
import { commands } from "../bindings";
import { defaultModel } from "./modelState";
import { useChatModel } from "./useChatModel";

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
