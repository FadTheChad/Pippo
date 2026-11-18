import security from "@comark/vue/plugins/security";
import shiki from "@comark/vue/plugins/shiki";
import bash from "@shikijs/langs/bash";
import c from "@shikijs/langs/c";
import cpp from "@shikijs/langs/cpp";
import css from "@shikijs/langs/css";
import diff from "@shikijs/langs/diff";
import dockerfile from "@shikijs/langs/dockerfile";
import go from "@shikijs/langs/go";
import graphql from "@shikijs/langs/graphql";
import html from "@shikijs/langs/html";
import java from "@shikijs/langs/java";
import javascript from "@shikijs/langs/javascript";
import json from "@shikijs/langs/json";
import jsx from "@shikijs/langs/jsx";
import kotlin from "@shikijs/langs/kotlin";
import markdown from "@shikijs/langs/markdown";
import php from "@shikijs/langs/php";
import python from "@shikijs/langs/python";
import ruby from "@shikijs/langs/ruby";
import rust from "@shikijs/langs/rust";
import shellscript from "@shikijs/langs/shellscript";
import shellsession from "@shikijs/langs/shellsession";
import sql from "@shikijs/langs/sql";
import swift from "@shikijs/langs/swift";
import toml from "@shikijs/langs/toml";
import tsx from "@shikijs/langs/tsx";
import typescript from "@shikijs/langs/typescript";
import vue from "@shikijs/langs/vue";
import xml from "@shikijs/langs/xml";
import yaml from "@shikijs/langs/yaml";
import gruvboxDark from "@shikijs/themes/gruvbox-dark-medium";
import gruvboxLight from "@shikijs/themes/gruvbox-light-medium";
import { openUrl } from "@tauri-apps/plugin-opener";

export const markdownPlugins = [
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
  shiki({
    registerDefaultThemes: false,
    registerDefaultLanguages: false,
    themes: { light: gruvboxLight, dark: gruvboxDark },
    languages: [
      bash,
      c,
      cpp,
      css,
      diff,
      dockerfile,
      go,
      graphql,
      html,
      java,
      javascript,
      json,
      jsx,
      kotlin,
      markdown,
      php,
      python,
      ruby,
      rust,
      shellscript,
      shellsession,
      sql,
      swift,
      toml,
      tsx,
      typescript,
      vue,
      xml,
      yaml,
    ],
  }),
];

/** Never navigate the app window; hand http(s) and mailto links to the system. */
export function installExternalLinkHandler() {
  document.addEventListener("click", (event) => {
    if (event.defaultPrevented) return;
    const link = (event.target as HTMLElement | null)?.closest("a");
    const href = link?.getAttribute("href");
    if (!href) return;
    event.preventDefault();
    if (/^(https?:\/\/|mailto:)/i.test(href)) void openUrl(href);
  });
}
