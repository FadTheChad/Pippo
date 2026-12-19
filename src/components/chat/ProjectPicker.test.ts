// @vitest-environment happy-dom
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { computed } from "vue";
import ProjectPicker from "./ProjectPicker.vue";
import ProjectReview from "./ProjectReview.vue";

const disconnect = vi.hoisted(() => vi.fn());
vi.mock("../../composables/useProject", () => ({
  useProject: () => ({
    project: computed(() => ({
      id: "grant",
      name: "notes",
      root: "/notes",
      access: { writable: true, autoApply: false },
    })),
    busy: computed(() => false),
    restoreError: computed(() => undefined),
    disconnect,
    setAccess: vi.fn(),
  }),
}));
it("allows disconnect while a running chat waits for review", async () => {
  const wrapper = mount(ProjectPicker, {
    props: { contextKey: "chat", disabled: true },
    global: {
      stubs: {
        UModal: { template: '<div><slot/><slot name="body"/></div>' },
        UButton: { template: "<button><slot/></button>" },
        USwitch: true,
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
