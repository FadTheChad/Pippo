<script setup lang="ts">
import { getToolName } from "ai";
import { computed } from "vue";
import { parseJsonOr } from "../../lib/messages";
import { type ToolPart, toolStatusText } from "../../lib/tools";
import ProjectDiffView from "./ProjectDiffView.vue";
import type { SourceView } from "./projectDiff";

const props = defineProps<{ part: ToolPart }>();
const name = computed(() => getToolName(props.part));
const action = computed(() => toolStatusText(props.part, false));
const result = computed(() => {
  const raw =
    props.part.state === "output-available" ? props.part.output : null;
  const record = typeof raw === "string" ? parseJsonOr(raw, null) : raw;
  return record && typeof record === "object"
    ? (record as Record<string, unknown>)
    : {};
});
const path = computed(() =>
  typeof result.value.path === "string" ? result.value.path : "",
);
const source = computed<SourceView | undefined>(() => {
  const data = result.value;
  if (!path.value) return;
  if (name.value === "project_read" && typeof data.text === "string")
    return {
      before: null,
      after: data.text,
      path: path.value,
      startLine: Number(data.startLine) || 1,
      truncated: !!data.truncated,
    };
  if (data.applied !== true || data.status !== "applied") return;
  // Live writes still carry the full proposal. Prefer the reviewed diff, as
  // on reload, and only fall back to content for creations and older chats.
  const context = data.context;
  if (
    context &&
    typeof context === "object" &&
    "before" in context &&
    typeof context.before === "string" &&
    "after" in context &&
    typeof context.after === "string" &&
    "startLine" in context &&
    typeof context.startLine === "number"
  )
    return {
      path: path.value,
      before: context.before,
      after: context.after,
      startLine: context.startLine,
    };
  const input = props.part.input;
  if (!input || typeof input !== "object") return;
  if ("content" in input && typeof input.content === "string")
    return { path: path.value, before: null, after: input.content };
  if (
    "old" in input &&
    typeof input.old === "string" &&
    "new" in input &&
    typeof input.new === "string"
  )
    return {
      before: input.old,
      after: input.new,
      path: path.value,
      excerpt: true,
    };
});
const searching = computed(
  () => name.value === "project_search" || name.value === "project_grep",
);
const label = computed(() => {
  if (name.value === "project_read") return "Read";
  if (name.value === "project_list") return "Listed";
  if (name.value === "project_glob") return "Looked for files";
  if (searching.value) return "Searched";
  return action.value;
});
const entries = computed(() =>
  Array.isArray(result.value.entries) ? (result.value.entries as string[]) : [],
);
const matches = computed(() =>
  Array.isArray(result.value.matches)
    ? (result.value.matches as {
        path?: string;
        line: number;
        snippet: string;
      }[])
    : [],
);
const target = computed(() => {
  const { dir, pattern, query } = result.value;
  const scope =
    path.value || (typeof dir === "string" ? dir || "Project root" : "");
  if (name.value === "project_glob" && typeof pattern === "string")
    return scope ? `${pattern} · ${scope}` : pattern;
  if (!searching.value) return scope;
  // Single-file searches only return the path and matches, not the query.
  const input = props.part.input;
  const term =
    query ??
    (input && typeof input === "object" && "query" in input
      ? input.query
      : null);
  const filter = typeof pattern === "string" ? ` · ${pattern}` : "";
  return typeof term === "string" ? `“${term}”${filter} · ${scope}` : scope;
});
const emptyResult = computed(() => {
  if (entries.value.length || matches.value.length) return "";
  if (result.value.scanLimited) return "Scan limit reached";
  if (result.value.truncated) return "Partial results";
  if (
    Array.isArray(result.value.entries) ||
    Array.isArray(result.value.matches)
  )
    return name.value === "project_list" ? "No entries" : "No matches";
  return "";
});
</script>
<template>
  <ProjectDiffView v-if="source" :label="label" :change="source" />
  <UChatTool
    v-else
    :text="emptyResult ? `${label} · ${emptyResult}` : label"
    :suffix="target"
    :icon="searching || name==='project_glob'?'i-lucide-search':name==='project_list'?'i-lucide-folder-open':'i-lucide-file'"
    :unmount-on-hide="true"
    class="my-1 min-w-0"
    :ui="{trigger:'max-w-full gap-2 py-1.5 text-left',label:'flex min-w-0 items-baseline gap-2 text-xs font-medium',suffix:'min-w-0 truncate font-mono text-xs select-text group-data-[state=open]:break-all group-data-[state=open]:whitespace-pre-wrap',body:'max-h-64 overflow-auto p-2 text-default select-text',trailingIcon:'size-3.5'}"
  >
    <template v-if="entries.length || matches.length" #default>
      <div
        v-for="entry in entries"
        :key="entry"
        class="flex items-baseline gap-2 py-0.5 font-mono text-xs break-all whitespace-pre-wrap"
      >
        <UIcon
          :name="entry.endsWith('/')?'i-lucide-folder':'i-lucide-file'"
          class="shrink-0 text-muted"
        />{{ entry }}
      </div>
      <div
        v-for="(match, index) in matches"
        :key="index"
        class="py-1 font-mono text-xs"
      >
        <div class="flex items-baseline gap-2 text-muted">
          <span
            v-if="match.path"
            class="min-w-0 break-all whitespace-pre-wrap text-toned"
            >{{
              match.path
            }}</span
          >
          <span class="shrink-0">L{{ match.line }}</span>
        </div>
        <code class="block break-all whitespace-pre-wrap">{{
          match.snippet
        }}</code>
      </div>
      <p v-if="result.scanLimited" class="text-xs text-muted">
        Scan limit reached. Not all files were checked.
      </p>
      <p v-else-if="result.truncated" class="text-xs text-muted">
        Partial results
      </p>
    </template>
  </UChatTool>
  <p v-if="emptyResult && result.scanLimited" class="mb-2 text-xs text-muted">
    Not all files were checked.
  </p>
</template>
