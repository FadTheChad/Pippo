// @vitest-environment happy-dom
import { flushPromises, mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import { readerState } from "../../../composables/useStudyState";
import BookReader from "./BookReader.vue";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => p }));
vi.mock("@embedpdf/viewer-vue", () => ({
  PDFViewer: { name: "ViewerStub", emits: ["ready"], template: "<div />" },
}));
it("lets a failed PDF reopen without remounting its book workspace", async () => {
  const w = mount(BookReader, {
    props: { bookId: "failed", pdfPath: "missing.pdf", navigationRequest: 0 },
    global: {
      stubs: {
        UAlert: {
          props: ["description", "actions"],
          template: `<button @click="actions[0].onClick()">{{description}}</button>`,
        },
      },
    },
  });
  await flushPromises();
  let fail: (event: { error: { message: string } }) => void = () => {
    throw new Error("Not subscribed");
  };
  const off = vi.fn();
  w.getComponent({ name: "ViewerStub" }).vm.$emit("ready", {
    tryGet: () => null,
    documents: {
      onOpened: () => vi.fn(),
      onOpenFailed: (handler: typeof fail) => {
        fail = handler;
        return off;
      },
    },
  });
  fail({ error: { message: "File unavailable" } });
  await flushPromises();
  expect(w.get("button").text()).toBe("File unavailable");
  await w.get("button").trigger("click");
  await flushPromises();
  expect(w.findComponent({ name: "ViewerStub" }).exists()).toBe(true);
  expect(off).toHaveBeenCalledOnce();
  w.unmount();
});
it("restores page, zoom and offset on return, but an explicit citation takes precedence", async () => {
  localStorage.removeItem("pippo:reading:reader");
  const saved = {
    pageIndex: 8,
    zoom: { level: 1.5 },
    anchor: { x: 0.5, y: 0.4 },
    scrollBehavior: "smooth",
  };
  const stage = {
    getPageCount: () => 25,
    getViewState: () => saved,
    applyViewState: vi.fn(),
    goToPage: vi.fn(),
    onPageChanged: () => vi.fn(),
    onMotionEnded: () => vi.fn(),
  };
  async function open() {
    const w = mount(BookReader, {
      props: { bookId: "reader", pdfPath: "book.pdf", navigationRequest: 0 },
    });
    await flushPromises();
    w.getComponent({ name: "ViewerStub" }).vm.$emit("ready", {
      tryGet: () => stage,
      documents: { onOpened: () => vi.fn(), onOpenFailed: () => vi.fn() },
    });
    return w;
  }
  const first = await open();
  first.unmount();
  const back = await open();
  expect(stage.applyViewState).toHaveBeenCalledWith(saved);
  back.unmount();
  readerState("reader").page = 12;
  const cited = await open();
  expect(stage.goToPage).toHaveBeenLastCalledWith(11);
  expect(stage.applyViewState).toHaveBeenLastCalledWith({
    ...saved,
    pageIndex: 11,
  });
  cited.unmount();
});
