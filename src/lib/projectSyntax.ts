import { getHighlighter } from "@comark/plugin-shiki/core";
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
import { codeToTokens, createCssVariablesTheme } from "shiki/core";

const codeTheme = createCssVariablesTheme({ name: "pippo" });

export const syntaxOptions = {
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
};

const extensions = new Map([
  ["bash", "shellscript"],
  ["c", "c"],
  ["cc", "cpp"],
  ["cjs", "javascript"],
  ["cpp", "cpp"],
  ["css", "css"],
  ["cts", "typescript"],
  ["cxx", "cpp"],
  ["diff", "diff"],
  ["dockerfile", "dockerfile"],
  ["go", "go"],
  ["gql", "graphql"],
  ["graphql", "graphql"],
  ["h", "c"],
  ["hpp", "cpp"],
  ["htm", "html"],
  ["html", "html"],
  ["java", "java"],
  ["js", "javascript"],
  ["json", "json"],
  ["jsx", "jsx"],
  ["kt", "kotlin"],
  ["kts", "kotlin"],
  ["markdown", "markdown"],
  ["md", "markdown"],
  ["mjs", "javascript"],
  ["mts", "typescript"],
  ["patch", "diff"],
  ["php", "php"],
  ["py", "python"],
  ["pyi", "python"],
  ["rb", "ruby"],
  ["rs", "rust"],
  ["sh", "shellscript"],
  ["sql", "sql"],
  ["svg", "xml"],
  ["swift", "swift"],
  ["toml", "toml"],
  ["ts", "typescript"],
  ["tsx", "tsx"],
  ["vue", "vue"],
  ["xml", "xml"],
  ["yaml", "yaml"],
  ["yml", "yaml"],
  ["zsh", "shellscript"],
]);

let highlighter: ReturnType<typeof getHighlighter> | undefined;

export async function highlightLines(
  path: string,
  code: string,
): Promise<{ content: string; color?: string }[][]> {
  const filename = path.slice(
    Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1,
  );
  const dot = filename.lastIndexOf(".");
  const lang =
    dot === -1 && filename.toLowerCase() !== "dockerfile"
      ? undefined
      : extensions.get(filename.slice(dot + 1).toLowerCase());
  // Avoid running synchronous grammars over large or minified tool output.
  if (!lang || code.length > 100_000 || /^.{4097}/m.test(code)) {
    return code.split(/\r?\n/).map((content) => [{ content }]);
  }

  highlighter ??= getHighlighter(syntaxOptions);
  return codeToTokens(await highlighter, code, {
    lang,
    theme: codeTheme,
  }).tokens;
}
