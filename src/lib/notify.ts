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
  if (toaster) {
    // Recovery belongs beside the failed task. Keep notices with actions or
    // reasons readable for longer than a simple success confirmation.
    const duration =
      toast.actions?.length || toast.color === "error" ? 9000 : 3500;
    toaster.add({
      duration,
      progress: false,
      ...toast,
      ui: {
        title: "wrap-anywhere",
        description:
          "max-h-[25dvh] overflow-auto whitespace-pre-line wrap-anywhere",
        ...toast.ui,
      },
    });
  } else console.warn("[notify] no toaster installed:", toast.title);
}

export function notifyError(title: string, error: unknown) {
  notify({ title, description: errorText(error), color: "error" });
}
