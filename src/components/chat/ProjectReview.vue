<script setup lang="ts">
import { computed } from "vue";
import type { ProjectChange } from "../../bindings";
import { projectDiff } from "./projectDiff";

const props = defineProps<{ change: ProjectChange; busy: boolean }>();
const emit = defineEmits<{ decide: [apply: boolean] }>();
const blocks = computed(() => projectDiff(props.change));
const creating = computed(() => props.change.before === null);
</script>

<template>
  <UChatTool
    variant="card"
    :text="change.path"
    :suffix="creating ? 'New file' : 'Edit'"
    :icon="creating?'i-lucide-file-plus':'i-lucide-file-pen'"
    :ui="{label:'font-mono text-xs break-all whitespace-pre-wrap'}"
    :actions="[
      {label:'Decline',color:'neutral',variant:'ghost',size:'sm',disabled:busy,onClick:()=>emit('decide',false)},
      {label:'Apply',icon:'i-lucide-check',size:'sm',disabled:busy,onClick:()=>emit('decide',true)}
    ]"
  >
    <p v-if="!change.after" class="mb-2 text-sm text-muted">
      {{ creating ? 'Create an empty file' : 'Clear file contents' }}
    </p>
    <pre
      v-if="blocks.length"
      class="max-h-[min(32dvh,22rem)] overflow-auto rounded-md bg-muted py-2 font-mono text-xs/5 select-text"
    ><code class="block w-max min-w-full"><span v-for="(block,index) in blocks" :key="index" class="block px-3" :class="{'bg-error/10':block.kind==='removed','bg-success/10':block.kind==='added','text-muted':block.kind==='context'}">{{block.text}}</span></code></pre>
  </UChatTool>
</template>
