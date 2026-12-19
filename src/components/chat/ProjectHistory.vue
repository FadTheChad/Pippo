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
  const input = props.part.input;
  if (!input || typeof input !== "object") return;
  if ("content" in input && typeof input.content === "string")
    return { path: path.value, before: null, after: input.content };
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
const label = computed(() => {
  if (name.value === "project_read") return "Read";
  if (name.value === "project_list") return "Listed";
  if (name.value === "project_search") return "Searched";
  return action.value;
});
const entries = computed(() =>
  Array.isArray(result.value.entries) ? (result.value.entries as string[]) : [],
);
const matches = computed(() =>
  Array.isArray(result.value.matches)
    ? (result.value.matches as { line: number; snippet: string }[])
    : [],
);
const target = computed(
  () =>
    path.value ||
    (typeof result.value.dir === "string"
      ? result.value.dir || "Project root"
      : ""),
);
</script>
<template>
  <ProjectDiffView v-if="source" :label="label" :change="source" />
  <UChatTool
    v-else
    :text="label"
    :suffix="target"
    :icon="name==='project_search'?'i-lucide-search':name==='project_list'?'i-lucide-folder-open':'i-lucide-file'"
    :unmount-on-hide="true"
    class="my-1"
    :ui="{trigger:'gap-2 py-1.5',label:'flex min-w-0 items-baseline gap-2 text-xs font-medium',suffix:'truncate font-mono text-xs',body:'max-h-64 overflow-auto p-2',trailingIcon:'size-3.5'}"
  >
    <template
      v-if="Array.isArray(result.entries)||Array.isArray(result.matches)"
      #default
    >
      <div
        v-for="entry in entries"
        :key="entry"
        class="flex items-center gap-2 py-0.5 font-mono text-xs break-all"
      >
        <UIcon
          :name="entry.endsWith('/')?'i-lucide-folder':'i-lucide-file'"
          class="shrink-0 text-muted"
        />{{ entry }}
      </div>
      <div
        v-for="(match, index) in matches"
        :key="index"
        class="flex gap-3 py-1 font-mono text-xs"
      >
        <span class="shrink-0 text-muted">L{{ match.line }}</span
        ><code class="break-all whitespace-pre-wrap">{{ match.snippet }}</code>
      </div>
      <p v-if="!entries.length && !matches.length" class="text-xs text-muted">
        {{ name==='project_list'?'No entries':'No matches' }}
      </p>
      <p v-if="result.truncated" class="text-xs text-muted">Partial results</p>
    </template>
  </UChatTool>
</template>
