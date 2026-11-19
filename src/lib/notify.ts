import { errorText } from "../transport";

type Toaster = Pick<ReturnType<typeof useToast>, "add">;
type ToastInput = Parameters<Toaster["add"]>[0];

let toaster: Toaster | undefined;

/**
 * useToast() injects, so it only works during component setup. App.vue hands
 * its instance over once; module-level code then notifies through it.
 */
export function installNotifier(t: Toaster) {
  toaster = t;
}

export function notify(toast: ToastInput) {
  if (toaster) toaster.add(toast);
  else console.warn("[notify] no toaster installed:", toast.title);
}

export function notifyError(title: string, error: unknown) {
  notify({ title, description: errorText(error), color: "error" });
}
