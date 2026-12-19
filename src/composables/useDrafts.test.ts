// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from "vitest";
import { useDrafts } from "./useDrafts";

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

it("restores exact unsent text only for saved conversations and forgets sent and deleted drafts", async () => {
  const drafts = useDrafts();
  drafts.set("new:tab", "temporary");
  drafts.set("chat", "  unfinished\nquestion  ");
  drafts.set("other", "second");
  expect(drafts.get("new:tab")).toBe("temporary");
  drafts.forget("new:tab");
  expect(drafts.get("new:tab")).toBe("");
  drafts.set("new:tab", "not saved");

  // Reimport after each reset so the in-memory cache cannot satisfy a read.
  vi.resetModules();
  const restored = (await import("./useDrafts")).useDrafts();
  expect(restored.get("new:tab")).toBe("");
  expect(restored.get("chat")).toBe("  unfinished\nquestion  ");
  expect(restored.get("other")).toBe("second");
  restored.set("chat", "");
  restored.forget("other");
  vi.resetModules();
  const reopened = (await import("./useDrafts")).useDrafts();
  expect(reopened.get("chat")).toBe("");
  expect(reopened.get("other")).toBe("");
});
