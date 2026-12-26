import { expect, it, vi } from "vitest";
import {
  commands,
  type ProjectInfo_Serialize as ProjectInfo,
} from "../bindings";
import {
  forgetProject,
  projectId,
  promoteProject,
  receiveReview,
  restoreProject,
  useProject,
} from "./useProject";

vi.mock("../bindings", () => ({
  commands: {
    attachProject: vi.fn(),
    restoreProject: vi.fn(),
    forgetSavedProject: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    promoteProject: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    projectAccess: vi.fn(),
    disconnectProject: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    resolveProjectChange: vi.fn(),
  },
}));
vi.mock("../lib/notify", () => ({ notify: vi.fn(), notifyError: vi.fn() }));
const folder: ProjectInfo = {
  id: "grant",
  name: "Manuscript",
  root: "/books/Manuscript",
  access: { writable: false, autoApply: true },
};
it("does not open a review for an automatic project and preserves its policy on failed changes", async () => {
  const state = useProject(() => "auto");
  vi.mocked(commands.attachProject).mockResolvedValueOnce({
    status: "ok",
    data: folder,
  });
  await state.attach();
  vi.mocked(commands.projectAccess).mockResolvedValueOnce({
    status: "ok",
    data: { ...folder, access: { writable: true, autoApply: true } },
  });
  await state.setAccess({ writable: true, autoApply: true });
  expect(commands.projectAccess).toHaveBeenLastCalledWith("grant", {
    writable: true,
    autoApply: true,
  });
  receiveReview("auto", "grant", {
    revision: "unexpected",
    path: "file",
    before: null,
    after: "text",
  });
  expect(state.reviews.value).toEqual([]);
  vi.mocked(commands.projectAccess).mockResolvedValueOnce({
    status: "error",
    error: { kind: "database", message: "locked" },
  });
  await state.setAccess({ writable: true, autoApply: false });
  expect(state.project.value?.access.autoApply).toBe(true);
  await state.disconnect();
});
it("binds a draft to the created conversation and approves the exact reviewed revision", async () => {
  let key = "new:page";
  const state = useProject(() => key);
  vi.mocked(commands.attachProject).mockResolvedValueOnce({
    status: "ok",
    data: folder,
  });
  await state.attach();
  await promoteProject(key, "chat");
  expect(projectId(key)).toBeNull();
  expect(projectId("other")).toBeNull();
  key = "chat";
  const writable = { ...folder, access: { writable: true, autoApply: false } };
  vi.mocked(commands.projectAccess).mockResolvedValueOnce({
    status: "ok",
    data: writable,
  });
  await state.setAccess({ writable: true, autoApply: false });
  const change = {
    path: "one.txt",
    before: "draft",
    after: "final",
    revision: "reviewed",
  };
  receiveReview(key, "detached", change);
  expect(state.reviews.value).toEqual([]);
  receiveReview(key, "grant", change);
  receiveReview(key, "grant", {
    ...change,
    revision: "other",
    path: "second.md",
  });
  await state.resolve("stale", true);
  expect(commands.resolveProjectChange).not.toHaveBeenCalled();
  vi.mocked(commands.resolveProjectChange).mockResolvedValueOnce({
    status: "ok",
    data: null,
  });
  await state.resolve(change.revision, true);
  expect(commands.resolveProjectChange).toHaveBeenCalledWith(
    "grant",
    "reviewed",
    true,
  );
  expect(state.reviews.value.map((c) => c.path)).toEqual(["second.md"]);
  receiveReview(key, "grant", null);
  expect(state.reviews.value).toEqual([]);
  await state.disconnect();
  expect(state.project.value).toBeUndefined();
});
it("restores only the matching conversation and clears a missing folder explicitly", async () => {
  const state = useProject(() => "saved");
  vi.mocked(commands.restoreProject).mockResolvedValueOnce({
    status: "ok",
    data: { ...folder, access: { writable: true, autoApply: false } },
  });
  await restoreProject("saved");
  expect(state.project.value?.access.writable).toBe(true);
  expect(projectId("other")).toBeNull();
  await state.disconnect();
  vi.mocked(commands.restoreProject).mockRejectedValueOnce(new Error("Moved"));
  await restoreProject("saved");
  expect(state.project.value).toBeUndefined();
  expect(state.restoreError.value).toContain("reconnect");
  await state.disconnect();
  expect(commands.forgetSavedProject).toHaveBeenCalledWith("saved");
  expect(state.restoreError.value).toBeUndefined();
});
it("revokes a late native selection when its draft closed while picking", async () => {
  const state = useProject(() => "new:closed");
  const late =
    Promise.withResolvers<Awaited<ReturnType<typeof commands.attachProject>>>();
  vi.mocked(commands.attachProject).mockReturnValueOnce(late.promise);
  const picking = state.attach();
  forgetProject("new:closed");
  late.resolve({ status: "ok", data: { ...folder, id: "late" } });
  await picking;
  expect(commands.disconnectProject).toHaveBeenCalledWith("late");
  expect(state.project.value).toBeUndefined();
});
