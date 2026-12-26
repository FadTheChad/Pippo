// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { computed, ref } from "vue";
import ProjectPicker from "./ProjectPicker.vue";
import ProjectReview from "./ProjectReview.vue";

const disconnect = vi.hoisted(() => vi.fn());
const setAccess = vi.hoisted(() => vi.fn());
const access = ref({ writable: true, autoApply: false });
vi.mock("../../composables/useProject", () => ({
  useProject: () => ({
    project: computed(() => ({
      id: "grant",
      name: "notes",
      root: "/notes",
      access: access.value,
    })),
    busy: computed(() => false),
    restoreError: computed(() => undefined),
    disconnect,
    setAccess,
  }),
}));
it("allows disconnect while a running chat waits for review", async () => {
  const wrapper = mount(ProjectPicker, {
    props: { contextKey: "chat", disabled: true },
    global: {
      stubs: {
        UModal: { template: '<div><slot/><slot name="body"/></div>' },
        UButton: { template: "<button><slot/></button>" },
        URadioGroup: true,
      },
    },
  });
  const button = wrapper
    .findAll("button")
    .find((b) => b.text() === "Disconnect");
  if (!button) throw new Error("Missing disconnect button");
  await button.trigger("click");
  expect(disconnect).toHaveBeenCalledOnce();
  wrapper.unmount();
});
it("uses read-only for a dormant auto-apply flag and requires an explicit write policy", async () => {
  access.value = { writable: false, autoApply: true };
  const wrapper = mount(ProjectPicker, {
    props: { contextKey: "chat", disabled: false },
    global: {
      stubs: {
        UModal: { template: '<div><slot/><slot name="body"/></div>' },
        UButton: { template: "<button><slot/></button>" },
        URadioGroup: {
          props: ["items", "modelValue"],
          template: `<div><button v-for="item in items" :aria-pressed="modelValue===item.value" @click="$emit('update:modelValue',item.value)">{{item.label}}</button></div>`,
        },
      },
    },
  });
  try {
    expect(wrapper.get('[aria-pressed="true"]').text()).toBe("Read only");
    expect(wrapper.get("button").text()).toContain("Read-only");
    const choices = wrapper.findAll("button[aria-pressed]");
    await choices[1].trigger("click");
    expect(setAccess).toHaveBeenCalledWith({
      writable: true,
      autoApply: false,
    });
    await choices[2].trigger("click");
    expect(setAccess).toHaveBeenLastCalledWith({
      writable: true,
      autoApply: true,
    });
  } finally {
    wrapper.unmount();
    access.value = { writable: true, autoApply: false };
  }
});
it("shows literal changes inline and prevents a second decision while saving", async () => {
  const wrapper = mount(ProjectReview, {
    props: {
      change: {
        path: "one.md",
        before: "draft",
        after: "<script>literal</script>",
        revision: "r1",
      },
      busy: false,
    },
    global: {
      stubs: {
        UIcon: true,
        UScrollArea: {
          props: ["items"],
          template: '<div><slot v-for="row in items" :item="row"/></div>',
        },
        UButton: {
          props: ["label", "disabled"],
          template: '<button :disabled="disabled">{{label}}</button>',
        },
      },
    },
  });
  expect(wrapper.get(".removed code").text()).toBe("draft");
  expect(wrapper.get(".added code").text()).toBe("<script>literal</script>");
  const [decline, apply] = wrapper.findAll("button").slice(-2);
  await apply.trigger("click");
  await wrapper.setProps({ busy: true });
  await decline.trigger("click");
  expect(wrapper.emitted("decide")).toEqual([[true]]);
  await wrapper.setProps({ busy: false });
  await decline.trigger("click");
  expect(wrapper.emitted("decide")).toEqual([[true], [false]]);
  wrapper.unmount();
});
