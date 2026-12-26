// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { createMemoryHistory, createRouter } from "vue-router";
import { useDrafts } from "./useDrafts";
import { hasDraftContext, setContext } from "./useStudyState";
import { useTabs } from "./useTabs";

vi.mock("../router", async () => {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: ["/new/:draftId", "/c/:id", "/library"].map((path) => ({
      path,
      component: { template: "<div/>" },
    })),
  });
  await router.replace("/new/first");
  return { router };
});
vi.mock("./useChatSessions", () => ({
  useChatSessions: () => ({ retain: vi.fn(), release: vi.fn() }),
}));

const tabs = useTabs();
const drafts = useDrafts();
afterEach(async () => {
  tabs.cancelClose();
  await tabs.openDraft({ newTab: true });
  await tabs.closeOthers(tabs.activeTabId.value);
  await tabs.confirmCloseDiscard();
  await nextTick();
});

it("does not prompt for an empty draft or replace the final draft", async () => {
  const first = tabs.activeTabId.value;
  await tabs.openDraft({ newTab: true });
  await tabs.closeTab(tabs.activeTabId.value);
  expect(tabs.activeTabId.value).toBe(first);
  await tabs.closeTab(first);
  expect(tabs.tabs.value.map((tab) => tab.id)).toEqual([first]);
  expect(tabs.pendingClose.value).toBeUndefined();
});

it("keeps an unsent prompt on cancel and discards it only after confirmation", async () => {
  const draft = tabs.activeTabId.value;
  drafts.set(`new:${draft}`, "unfinished");
  await tabs.openDraft({ newTab: true });
  const next = tabs.activeTabId.value;
  await tabs.closeTab(draft);
  expect(tabs.pendingClose.value?.count).toBe(1);
  tabs.cancelClose();
  expect(tabs.tabs.value.map((tab) => tab.id)).toEqual([draft, next]);
  expect(drafts.get(`new:${draft}`)).toBe("unfinished");
  await tabs.closeTab(draft);
  await tabs.confirmCloseDiscard();
  await nextTick();
  expect(tabs.pendingClose.value).toBeUndefined();
  expect(tabs.tabs.value.map((tab) => tab.id)).toEqual([next]);
  expect(drafts.get(`new:${draft}`)).toBe("");
});

it.each(["closeOthers", "closeToRight"] as const)(
  "protects only removed drafts during %s, including source-only drafts",
  async (operation) => {
    const keep = tabs.activeTabId.value;
    drafts.set(`new:${keep}`, "keep this");
    await tabs.openDraft({ newTab: true });
    const source = `new:${tabs.activeTabId.value}`;
    setContext(source, { library: { mode: "selected", books: ["b"] } });
    await tabs.openDraft({ newTab: true });
    drafts.set(`new:${tabs.activeTabId.value}`, "question");
    await tabs.openDraft({ newTab: true });
    await tabs[operation](keep);
    expect(tabs.pendingClose.value?.count).toBe(2);
    expect(hasDraftContext(source)).toBe(true);
    await tabs.confirmCloseDiscard();
    expect(hasDraftContext(source)).toBe(false);
    expect(tabs.activeTabId.value).toBe(keep);
    expect(drafts.get(`new:${keep}`)).toBe("keep this");
  },
);

it("does not close an already promoted draft using a stale confirmation", async () => {
  await tabs.openDraft({ newTab: true });
  const draft = tabs.activeTabId.value;
  drafts.set(`new:${draft}`, "sending");
  await tabs.closeTab(draft);
  expect(tabs.pendingClose.value?.count).toBe(1);
  await tabs.promoteDraft(draft, "saved");
  await tabs.confirmCloseDiscard();
  expect(tabs.activeTab.value).toMatchObject({
    kind: "chat",
    conversationId: "saved",
  });
  expect(tabs.pendingClose.value).toBeUndefined();
  await tabs.closeTab(draft);
  expect(tabs.tabs.value.some((tab) => tab.id === draft)).toBe(false);
});
