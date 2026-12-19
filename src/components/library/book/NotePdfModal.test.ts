// @vitest-environment happy-dom
import { enableAutoUnmount, mount } from "@vue/test-utils";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { commands, type NoteDto, type PdfPreview } from "../../../bindings";
import { usePdfExport } from "../../../composables/usePdfExport";
import { exported } from "../../../lib/export";
import NotePdfModal from "./NotePdfModal.vue";

vi.mock("../../../bindings", () => ({
  commands: {
    previewNotePdf: vi.fn(),
    exportNotePdf: vi.fn(),
    notePdfThemes: vi.fn(),
  },
}));
vi.mock("../../../lib/export", () => ({ exported: vi.fn() }));

const note: NoteDto = {
  id: "n",
  title: "Field notes",
  content: "Leaves",
  status: "done",
  bookId: "b",
  model: null,
  error: null,
  updatedAt: 1,
  createdAt: 1,
  sectionIds: [],
  resumable: false,
};
const preview = vi.mocked(commands.previewNotePdf);
const result = (label: string) => ({
  status: "ok" as const,
  data: {
    pages: [`<svg><title>${label}</title></svg>`],
    style: "",
  } satisfies PdfPreview,
});
const options = usePdfExport();
function show() {
  return mount(NotePdfModal, {
    props: { note, open: true },
    global: {
      stubs: {
        UModal: {
          template: '<div><slot name="body"/><slot name="footer"/></div>',
        },
        UAlert: {
          props: ["actions", "description"],
          template:
            '<button class="retry" @click="actions[0].onClick()">{{description}}</button>',
        },
        UButton: {
          props: ["label"],
          template: '<button :aria-label="label">{{label}}</button>',
        },
        UScrollArea: {
          template: '<div><slot :item="items[0]" :index="0"/></div>',
          props: ["items"],
        },
        USkeleton: true,
        URadioGroup: true,
        USwitch: true,
      },
    },
  });
}
async function settle() {
  await nextTick();
  await vi.advanceTimersByTimeAsync(100);
}
enableAutoUnmount(afterEach);
beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  options.value = {
    theme: "sepia",
    typeface: "book",
    textSize: "medium",
    paper: "a4",
    contents: true,
    bookDetails: true,
    pageNumbers: true,
  };
  vi.mocked(commands.notePdfThemes).mockResolvedValue({
    status: "ok",
    data: [
      {
        label: "Sepia",
        description: "",
        value: "sepia",
        preview: "",
        colors: [{ token: "ink", value: "var(--ui-text)" }],
      },
      {
        label: "Paper",
        description: "",
        value: "paper",
        preview: "",
        colors: [{ token: "ink", value: "var(--ui-text-muted)" }],
      },
    ],
  });
  preview.mockResolvedValue(result("current"));
});
afterEach(() => {
  vi.useRealTimers();
});

it("typesets only the latest pending layout and repaints without a new request", async () => {
  const first = Promise.withResolvers<{ status: "ok"; data: PdfPreview }>();
  preview.mockReturnValueOnce(first.promise);
  const modal = show();
  await settle();
  options.value.paper = "letter";
  await settle();
  options.value.typeface = "classic";
  await settle();
  options.value.textSize = "large";
  await settle();
  expect(preview).toHaveBeenCalledTimes(1);
  first.resolve(result("stale"));
  await settle();
  expect(preview).toHaveBeenLastCalledWith("n", { ...options.value });
  expect(modal.get('[role="img"]').text()).toBe("current");
  options.value.theme = "paper";
  options.value.pageNumbers = false;
  await settle();
  const layer = modal.get('[role="img"] svg').element
    .parentElement as HTMLElement;
  expect(layer.style.getPropertyValue("--pdf-ink")).toBe(
    "var(--ui-text-muted)",
  );
  expect(layer.style.getPropertyValue("--pdf-folio")).toBe("transparent");
  expect(preview).toHaveBeenCalledTimes(2);
});

it("drops waiting and debounced previews when closed", async () => {
  const first = Promise.withResolvers<{ status: "ok"; data: PdfPreview }>();
  preview.mockReturnValueOnce(first.promise);
  const modal = show();
  await settle();
  options.value.contents = false;
  await settle();
  await modal.setProps({ open: false });
  first.resolve(result("stale"));
  await settle();
  await modal.setProps({ open: true });
  await modal.setProps({ open: false });
  await settle();
  expect(preview).toHaveBeenCalledTimes(1);
  expect(modal.find('[role="img"]').exists()).toBe(false);
});

it("keeps the last preview while loading, retries a failed refresh and saves only once ready", async () => {
  const modal = show();
  await settle();
  const save = modal.get('button[aria-label="Save PDF"]');
  preview.mockRejectedValueOnce(new Error("layout failed"));
  options.value.textSize = "large";
  await nextTick();
  expect(modal.get('[role="img"]').text()).toBe("current");
  expect(save.attributes("disabled")).toBeDefined();
  await settle();
  expect(modal.get(".retry").text()).toBe("layout failed");
  expect(save.attributes("disabled")).toBeDefined();
  preview.mockResolvedValueOnce(result("recovered"));
  await modal.get(".retry").trigger("click");
  await settle();
  expect(modal.get('[role="img"]').text()).toBe("recovered");
  expect(save.attributes("disabled")).toBeUndefined();
  vi.mocked(commands.exportNotePdf)
    .mockResolvedValueOnce({ status: "ok", data: null })
    .mockResolvedValueOnce({ status: "ok", data: "Field.pdf" });
  await save.trigger("click");
  expect(modal.emitted("update:open")).toBeUndefined();
  expect(exported).not.toHaveBeenCalled();
  await save.trigger("click");
  expect(commands.exportNotePdf).toHaveBeenLastCalledWith("n", {
    ...options.value,
  });
  expect(exported).toHaveBeenCalledWith("PDF saved", "Field.pdf");
  expect(modal.emitted("update:open")).toEqual([[false]]);
});
