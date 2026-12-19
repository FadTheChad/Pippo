import { computed, shallowReactive } from "vue";
import { commands, type ProjectChange, type ProjectInfo } from "../bindings";
import { notifyError } from "../lib/notify";

// Folder handles live only in Rust. Never persist capability IDs with tabs.
const attached = shallowReactive(new Map<string, ProjectInfo>());
const pending = shallowReactive(new Map<string, symbol>());
const waiting = shallowReactive(new Map<string, ProjectChange[]>());
export function projectId(key: string) {
  return attached.get(key)?.id ?? null;
}
export function promoteProject(from: string, to: string) {
  const current = attached.get(from);
  if (current) {
    attached.set(to, current);
    attached.delete(from);
  }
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
  if (!current?.writable || current.id !== grant) return;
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
      if (!result.writable || current?.id !== result.id) waiting.delete(key);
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
    waiting.delete(key);
    attached.delete(key);
    pending.delete(key);
    if (id) await revoke(id);
  }
  function setWritable(value: boolean) {
    return operation(async (_, current) => {
      if (!current) return null;
      const result = await commands.projectAccess(current.id, value);
      if (result.status === "error") throw result.error;
      return result.data;
    });
  }
  async function resolve(revision: string, apply: boolean) {
    const key = context();
    const id = projectId(key);
    if (
      !id ||
      busy.value ||
      !reviews.value.some((c) => c.revision === revision)
    )
      return;
    const token = Symbol();
    pending.set(key, token);
    try {
      const result = await commands.resolveProjectChange(id, revision, apply);
      if (pending.get(key) !== token) return;
      const rest = waiting.get(key)?.filter((c) => c.revision !== revision);
      if (rest?.length) waiting.set(key, rest);
      else waiting.delete(key);
      if (result.status === "error") throw result.error;
    } catch (error) {
      notifyError(
        apply ? "Could not apply change" : "Could not decline change",
        error,
      );
    } finally {
      if (pending.get(key) === token) pending.delete(key);
    }
  }
  return { project, busy, reviews, attach, disconnect, setWritable, resolve };
}
