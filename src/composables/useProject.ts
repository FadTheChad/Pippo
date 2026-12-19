import { computed, shallowReactive } from "vue";
import {
  commands,
  type ProjectChange,
  type ProjectInfo_Serialize as ProjectInfo,
} from "../bindings";
import { notify, notifyError } from "../lib/notify";

// Folder handles live only in Rust. Never persist capability IDs with tabs.
const attached = shallowReactive(new Map<string, ProjectInfo>());
const pending = shallowReactive(new Map<string, symbol>());
const waiting = shallowReactive(new Map<string, ProjectChange[]>());
export function hasPendingReview(id: string) {
  return waiting.has(id);
}
export function projectId(key: string) {
  return attached.get(key)?.id ?? null;
}
const unavailable = shallowReactive(new Map<string, string>());
export async function restoreProject(key: string) {
  if (key.startsWith("new:") || attached.has(key) || pending.has(key)) return;
  const token = Symbol();
  pending.set(key, token);
  try {
    const r = await commands.restoreProject(key);
    if (r.status === "error") throw r.error;
    if (pending.get(key) !== token) {
      if (r.data) await revoke(r.data.id);
      return;
    }
    unavailable.delete(key);
    if (r.data) attached.set(key, r.data);
  } catch {
    if (pending.get(key) === token)
      unavailable.set(
        key,
        "Could not reconnect the saved folder. Choose it again or forget it to continue without files.",
      );
  } finally {
    if (pending.get(key) === token) pending.delete(key);
  }
}
export async function promoteProject(from: string, to: string) {
  const current = attached.get(from);
  if (!current) return true;
  if (!to.startsWith("new:")) {
    try {
      const r = await commands.promoteProject(current.id, to);
      if (r.status === "error") throw r.error;
      if (attached.get(from) !== current) return false;
    } catch (error) {
      notifyError("Could not save the project folder", error);
      return false;
    }
  }
  attached.set(to, current);
  attached.delete(from);
  return true;
}
async function revoke(id: string) {
  try {
    const result = await commands.disconnectProject(id);
    if (result.status === "error") throw result.error;
  } catch (error) {
    notifyError("Could not disconnect folder", error);
  }
}
export function forgetProject(key: string) {
  unavailable.delete(key);
  pending.delete(key);
  waiting.delete(key);
  const current = attached.get(key);
  attached.delete(key);
  if (current) void revoke(current.id);
}

// Reviews survive tab switches, but never become chat messages or model input.
export function receiveReview(
  key: string,
  grant: string,
  change: ProjectChange | null,
) {
  const current = attached.get(key);
  if (
    !current?.access.writable ||
    current.access.autoApply ||
    current.id !== grant
  )
    return;
  if (!change) {
    waiting.delete(key);
    return;
  }
  const entries = waiting.get(key) ?? [];
  if (!entries.some((item) => item.revision === change.revision))
    waiting.set(key, [...entries, change]);
}
export function useProject(context: () => string) {
  const reviews = computed(() => waiting.get(context()) ?? []);
  const project = computed(() => attached.get(context()));
  const restoreError = computed(() => unavailable.get(context()));
  const busy = computed(() => pending.has(context()));
  async function operation(
    work: (
      key: string,
      current: ProjectInfo | undefined,
    ) => Promise<ProjectInfo | null>,
  ) {
    const key = context();
    if (pending.has(key)) return;
    const current = attached.get(key);
    const token = Symbol();
    pending.set(key, token);
    try {
      const result = await work(key, current);
      if (!result) return;
      if (pending.get(key) !== token) {
        await revoke(result.id);
        return;
      }
      attached.set(key, result);
      unavailable.delete(key);
      if (
        !result.access.writable ||
        result.access.autoApply ||
        current?.id !== result.id
      )
        waiting.delete(key);
      if (current && current.id !== result.id) await revoke(current.id);
    } catch (error) {
      notifyError("Could not update project", error);
    } finally {
      if (pending.get(key) === token) pending.delete(key);
    }
  }
  function attach() {
    return operation(async (key) => {
      const result = await commands.attachProject(key);
      if (result.status === "error") throw result.error;
      return result.data;
    });
  }
  async function disconnect() {
    const key = context();
    const id = projectId(key);
    if (pending.has(key)) return;
    const token = Symbol();
    pending.set(key, token);
    try {
      const result = id
        ? await commands.disconnectProject(id)
        : await commands.forgetSavedProject(key);
      if (result.status === "error") throw result.error;
      if (pending.get(key) !== token) return;
      waiting.delete(key);
      attached.delete(key);
      unavailable.delete(key);
    } catch (error) {
      notifyError("Could not disconnect folder", error);
    } finally {
      if (pending.get(key) === token) pending.delete(key);
    }
  }
  function setAccess(change: Partial<ProjectInfo["access"]>) {
    return operation(async (_, current) => {
      if (!current) return null;
      const result = await commands.projectAccess(current.id, {
        ...current.access,
        ...change,
      });
      if (result.status === "error") throw result.error;
      return result.data;
    });
  }
  async function resolve(revision: string, apply: boolean) {
    const key = context();
    const id = projectId(key);
    const review = reviews.value.find((c) => c.revision === revision);
    if (!id || busy.value || !review) return;
    const token = Symbol();
    pending.set(key, token);
    try {
      const result = await commands.resolveProjectChange(id, revision, apply);
      if (pending.get(key) !== token) return;
      const rest = waiting.get(key)?.filter((c) => c.revision !== revision);
      if (rest?.length) waiting.set(key, rest);
      else waiting.delete(key);
      if (result.status === "error") {
        if (apply && result.error.kind === "database") {
          notifyError(
            "Change applied, but history could not be saved",
            result.error,
          );
          return;
        }
        throw result.error;
      }
      if (apply)
        notify({
          title: "Change applied",
          description: review.path,
          color: "success",
          ui: { description: "break-all" },
        });
    } catch (error) {
      notifyError(
        apply ? "Could not apply change" : "Could not decline change",
        error,
      );
    } finally {
      if (pending.get(key) === token) pending.delete(key);
    }
  }
  return {
    project,
    busy,
    reviews,
    restoreError,
    attach,
    disconnect,
    setAccess,
    resolve,
  };
}
