import math from "@comark/plugin-katex";
import shiki from "@comark/plugin-shiki";
import security from "@comark/vue/plugins/security";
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
import { openUrl } from "@tauri-apps/plugin-opener";
import { createCssVariablesTheme } from "shiki/core";

const codeTheme = createCssVariablesTheme({ name: "pippo" });

export const markdownPlugins = [
  shiki({
    registerDefaultThemes: false,
    registerDefaultLanguages: false,
    themes: { light: codeTheme, dark: codeTheme },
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
