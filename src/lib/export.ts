import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { notify, notifyError } from "./notify";
export function exported(title: string, path: string) {
  notify({
    title,
    description: path,
    color: "success",
    actions: [
      {
        label: "Show in folder",
        onClick: () =>
          revealItemInDir(path).catch((e) =>
            notifyError("Could not show file", e),
          ),
      },
    ],
  });
}
