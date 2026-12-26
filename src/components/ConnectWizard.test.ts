// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { commands } from "../bindings";
import { useConnectWizard } from "../composables/useConnectWizard";
import ConnectWizard from "./ConnectWizard.vue";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("../bindings", () => ({
  commands: {
    listProviders: vi.fn(),
    saveProvider: vi.fn(),
    listModels: vi.fn(),
    setDefaultModel: vi.fn(),
  },
}));

it("preserves details on Back, corrects the same saved connection and submits only a typed model ID", async () => {
  const provider = {
    id: "local",
    kind: "openaiCompatible",
    name: "Work",
    baseUrl: "http://localhost:1234/v1",
    hasApiKey: true,
  } as const;
  vi.mocked(commands.saveProvider).mockResolvedValue({
    status: "ok",
    data: provider,
  });
  vi.mocked(commands.listProviders).mockResolvedValue({
    status: "ok",
    data: [provider],
  });
  vi.mocked(commands.listModels).mockRejectedValue(new Error("Server offline"));
  vi.mocked(commands.setDefaultModel).mockResolvedValue({
    status: "ok",
    data: null,
  });
  const wizard = useConnectWizard();
  wizard.start();
  const w = mount(ConnectWizard, {
    attachTo: document.body,
    global: {
      stubs: {
        UModal: {
          template: '<div><slot name="body"/><slot name="footer"/></div>',
        },
        UStepper: {
          props: ["modelValue"],
          template: '<div><slot :name="modelValue"/></div>',
        },
        URadioGroup: {
          template: `<button @click="$emit('update:modelValue','openaiCompatible')">Compatible</button>`,
        },
        UButton: {
          props: ["label", "disabled"],
          template: '<button :disabled="disabled">{{label}}</button>',
        },
        UForm: {
          template: "<form @submit.prevent=\"$emit('submit')\"><slot/></form>",
          emits: ["submit"],
        },
        UFormField: { template: "<label><slot/></label>" },
        UInput: {
          props: ["modelValue"],
          template: `<input :value="modelValue" @input="$emit('update:modelValue', $event.target.value)"/>`,
        },
      },
    },
  });
  function button(label: string) {
    const node = w.findAll("button").find((b) => b.text() === label);
    if (!node) throw new Error(`Missing ${label}`);
    return node;
  }
  try {
    await button("Compatible").trigger("click");
    await button("Continue").trigger("click");
    const [name, url, key] = w.findAll("input");
    expect(document.activeElement).toBe(name.element);
    await name.setValue(provider.name);
    await url.setValue(provider.baseUrl);
    await key.setValue("user-key");
    await button("Back").trigger("click");
    await button("Continue").trigger("click");
    expect(w.findAll("input").map((field) => field.element.value)).toEqual([
      provider.name,
      provider.baseUrl,
      "user-key",
    ]);
    await w.get("form").trigger("submit");
    await flushPromises();
    expect(w.text()).toContain("Server offline");
    expect(w.get("input").element.value).toBe("");
    expect(button("Use model").element.disabled).toBe(true);
    await w.get("input").trigger("keydown", { key: "Enter" });
    expect(commands.setDefaultModel).not.toHaveBeenCalled();
    await button("Edit connection").trigger("click");
    const corrected = "http://localhost:4000/v1";
    await w.findAll("input")[1].setValue(corrected);
    await w.get("form").trigger("submit");
    await flushPromises();
    expect(commands.saveProvider).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: provider.id,
        baseUrl: corrected,
        apiKey: null,
      }),
    );
    await w.get("input").setValue("  custom-chat  ");
    await w
      .get("input")
      .trigger("keydown", { key: "Enter", isComposing: true });
    expect(commands.setDefaultModel).not.toHaveBeenCalled();
    await button("Use model").trigger("click");
    await flushPromises();
    expect(commands.setDefaultModel).toHaveBeenCalledWith({
      providerId: provider.id,
      model: "custom-chat",
    });
    expect(wizard.open.value).toBe(false);
  } finally {
    wizard.open.value = false;
    w.unmount();
  }
});
