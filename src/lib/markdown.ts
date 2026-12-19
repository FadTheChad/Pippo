import math from "@comark/plugin-katex";
import shiki from "@comark/plugin-shiki/core";
import security from "@comark/vue/plugins/security";
import { openUrl } from "@tauri-apps/plugin-opener";
import { syntaxOptions } from "./projectSyntax";

export const markdownPlugins = [
  shiki(syntaxOptions),
  math({ brackets: true }),
  security({
    blockedTags: [
      "script",
      "style",
      "iframe",
      "object",
      "embed",
      "form",
      "link",
      "base",
      "meta",
    ],
  }),
];

/**
 * Never navigate the app window; hand http(s) and mailto links to the system.
 * In-page `#fragment` links scroll instead, since the hash belongs to the router.
 */
export function installExternalLinkHandler() {
  document.addEventListener("click", (event) => {
    if (event.defaultPrevented) return;
    const link = (event.target as Element | null)?.closest("a");
    const href = link?.getAttribute("href");
    if (!href) return;
    event.preventDefault();
    if (href.startsWith("#")) {
      fragmentTarget(href)?.scrollIntoView({ block: "start" });
    } else if (/^(https?:\/\/|mailto:)/i.test(href)) {
      void openUrl(href);
    }
  });
}

function fragmentTarget(href: string) {
  try {
    const id = decodeURIComponent(href.slice(1));
    return id ? document.getElementById(id) : null;
  } catch {
    return null;
  }
}
