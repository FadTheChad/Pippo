<script setup lang="ts">
import { useClipboard } from "@vueuse/core";
import { computed, nextTick, ref, shallowRef, watchEffect } from "vue";
import { notifyError } from "../../lib/notify";
import { highlightLines } from "../../lib/projectSyntax";
import { projectDiff, type SourceView } from "./projectDiff";

const props = defineProps<{
  change: SourceView;
  label: string;
  pending?: boolean;
}>();
const open = ref(!!props.pending);
function centerChange({ el }: import("vue").VNode) {
  if (!diff.value || !(el instanceof Element)) return;
  const line = el.querySelector<HTMLElement>(".removed,.added");
  if (line && el.scrollHeight > el.clientHeight)
    el.scrollTop =
      line.getBoundingClientRect().top -
      el.getBoundingClientRect().top -
      Math.max(0, (el.clientHeight - 44) / 2);
}
const panel = ref<HTMLElement>();
async function toggle() {
  open.value = !open.value;
  if (open.value) {
    await nextTick();
    panel.value?.scrollIntoView({ block: "nearest" });
  }
}
const diff = computed(() => props.change.before !== null);
const rows = computed(() => projectDiff(props.change));
const count = computed(() => {
  let added = 0,
    removed = 0;
  for (const row of rows.value) {
    if (row.kind === "added") added++;
    else if (row.kind === "removed") removed++;
  }
  return { added, removed };
});
const start = computed(() => props.change.startLine ?? 1);
const digits = computed(() =>
  Math.max(2, String(start.value + rows.value.length).length),
);
const { copy, copied } = useClipboard();
const pathClipboard = useClipboard();
async function copyPath() {
  try {
    await pathClipboard.copy(props.change.path);
  } catch (e) {
    notifyError("Could not copy path", e);
  }
}
async function copyCode() {
  try {
    await copy(props.change.after);
  } catch (e) {
    notifyError("Could not copy code", e);
  }
}
const colors = shallowRef<Awaited<ReturnType<typeof highlightLines>>[]>([]);
watchEffect(async (cleanup) => {
  colors.value = [];
  if (!open.value) return;
  const { before, after, path } = props.change;
  let active = true;
  cleanup(() => {
    active = false;
  });
  const pair = await Promise.all([
    before ? highlightLines(path, before) : [],
    highlightLines(path, after),
  ]);
  if (active) colors.value = pair;
});
function tokens(row: ReturnType<typeof projectDiff>[number]) {
  if (row.next !== undefined) return colors.value[1]?.[row.next];
  if (row.old !== undefined) return colors.value[0]?.[row.old];
}
</script>
<template>
  <section
    ref="panel"
    class="file-view my-2 min-w-0 overflow-hidden rounded-xl border border-default"
    :class="pending?'border-primary/40':''"
  >
    <header class="flex items-center gap-1 bg-muted/60 pr-2">
      <button
        type="button"
        class="group flex min-w-0 flex-1 flex-wrap items-center gap-2 px-3 py-2.5 text-left text-xs hover:bg-elevated/50"
        :aria-expanded="open"
        @click="toggle"
      >
        <UIcon
          name="i-lucide-chevron-right"
          class="size-3.5 shrink-0 text-muted transition-transform motion-reduce:transition-none"
          :class="{'rotate-90':open}"
        />
        <span class="shrink-0 font-medium text-toned"
          >{{ label }}{{ ' ' }}</span
        >
        <span
          :title="change.path"
          class="min-w-0 flex-1 basis-16 text-left font-mono text-highlighted"
          :class="open?'break-all whitespace-pre-wrap':'truncate'"
          dir="rtl"
          ><bdi dir="ltr">{{ change.path }}</bdi></span
        >
        <span v-if="diff" class="flex shrink-0 gap-2 font-mono tabular-nums"
          ><span v-if="count.added" class="text-success"
            >+{{ count.added }}</span
          ><span v-if="count.removed" class="text-error"
            >−{{ count.removed }}</span
          ></span
        >
        <span v-if="change.excerpt" class="text-muted">Excerpt</span>
        <span v-if="!diff" class="shrink-0 text-muted tabular-nums"
          >{{ rows.length }} {{ rows.length===1?'line':'lines' }}
          {{ change.truncated?' · partial':'' }}</span
        >
      </button>
      <UButton
        v-if="open && change.after"
        :icon="copied?'i-lucide-check':'i-lucide-copy'"
        color="neutral"
        variant="ghost"
        size="xs"
        class="compact-action"
        :title="copied ? 'Copied' : diff?'Copy revised text':'Copy code'"
        :aria-label="copied ? 'Copied' : diff?'Copy revised text':'Copy code'"
        @click="copyCode"
      />
      <UButton
        v-if="open"
        :icon="pathClipboard.copied.value ? 'i-lucide-check' : 'i-lucide-link'"
        color="neutral"
        variant="ghost"
        size="xs"
        class="compact-action"
        title="Copy relative path"
        :aria-label="pathClipboard.copied.value ? 'Path copied' : 'Copy relative path'"
        @click="copyPath"
      />
    </header>
    <template v-if="open">
      <UScrollArea
        v-if="rows.length"
        v-slot="{item:row}"
        @vue:mounted="centerChange"
        :items="rows"
        :virtualize="rows.length>400?{estimateSize:22,skipMeasurement:true}:false"
        tabindex="0"
        :aria-label="`${label} ${change.path}`"
        class="source overflow-auto border-t border-default bg-default font-mono text-[13px] select-text"
        :style="{'--digits':`${digits}ch`}"
        :ui="{viewport:'min-w-full w-max'}"
      >
        <div
          v-if="row.kind==='gap'"
          class="h-[22px] bg-muted/60 px-4 text-xs leading-[22px] text-toned"
        >
          ⋯ {{ row.text }} unchanged lines
        </div>
        <div v-else class="line" :class="diff?row.kind:''">
          <span class="rail" aria-hidden="true">
            <span v-if="diff">{{ row.old===undefined?'':start+row.old }}</span
            ><span>{{ row.next===undefined?'':start+row.next }}</span>
            <b v-if="diff">{{
              row.kind==='added'?'+':row.kind==='removed'?'−':''
            }}</b>
          </span>
          <code
            ><template v-if="tokens(row)?.length"
              ><span
                v-for="(token, index) in tokens(row)"
                :key="index"
                :style="{'--syntax':token.color??'var(--ui-text-highlighted)'}"
                >{{
                  token.content
                }}</span
              ></template
            ><template v-else>{{ row.text }}</template></code
          >
          <span
            v-if="row.ending && !change.excerpt"
            class="ml-3 text-xs text-toned select-none"
            >{{
              row.ending
            }}</span
          >
        </div>
      </UScrollArea>
      <p v-else class="border-t border-default px-3 py-2 text-xs text-muted">
        Empty file
      </p>
      <p
        v-if="change.truncated || change.excerpt"
        class="border-t border-default px-3 py-1.5 text-xs text-muted"
      >
        {{
          change.truncated ? 'Only part of this file was returned.' : 'Only the edited passage is available.'
        }}
      </p>
    </template>
    <div
      v-if="$slots.default"
      class="flex items-center justify-end gap-2 border-t border-default px-3 py-2"
    >
      <slot />
    </div>
  </section>
</template>
<style scoped>
.source {
  max-height: clamp(
    6rem,
    calc(100dvh - var(--prompt-h, 0px) - 14rem),
    min(42dvh, 24rem)
  );
  overscroll-behavior: contain;
}
code span {
  color: color-mix(in oklch, var(--syntax) 73%, var(--ui-text-highlighted));
}
.file-view header .text-error,
.file-view header .text-success {
  color: color-mix(in oklch, var(--mark) 68%, var(--ui-text-highlighted));
}
.line {
  --row: var(--ui-bg);
  display: flex;
  background: var(--row);
  height: 22px;
  line-height: 22px;
  padding-right: 1rem;
  color: var(--ui-text-highlighted);
  white-space: pre;
  tab-size: 4;
}
.added,
.file-view header .text-success {
  --mark: var(--ui-success);
}
.removed,
.file-view header .text-error {
  --mark: var(--ui-error);
}
.added,
.removed {
  --row: color-mix(in oklch, var(--mark) 11%, var(--ui-bg));
  box-shadow: inset 2px 0 var(--mark);
}
.rail {
  position: sticky;
  left: 0;
  display: flex;
  gap: 1ch;
  align-items: center;
  flex: none;
  user-select: none;
  background: var(--row);
  border-left: 2px solid var(--mark, transparent);
  padding: 0 1.4ch;
  color: var(--ui-text-muted);
  font-variant-numeric: tabular-nums;
}
.rail span {
  width: var(--digits);
  text-align: right;
  font-size: 12px;
}
.rail b {
  width: 1ch;
  color: var(--mark);
}
</style>
