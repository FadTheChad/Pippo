<script setup lang="ts">
import { onMounted, ref, useTemplateRef } from "vue";

const props = withDefaults(
  defineProps<{ modelValue: string; label?: string }>(),
  { label: "Chat title" },
);
const emit = defineEmits<{ commit: [value: string]; cancel: [] }>();

const text = ref(props.modelValue);
const input = useTemplateRef<{ inputRef?: HTMLInputElement | null }>("input");
let done = false;

onMounted(() => {
  const el = input.value?.inputRef;
  el?.focus();
  el?.select();
});

function commit() {
  if (done) return;
  done = true;
  emit("commit", text.value);
}

function cancel() {
  if (done) return;
  done = true;
  emit("cancel");
}
</script>

<template>
  <UInput
    ref="input"
    v-model="text"
    size="sm"
    class="w-full"
    :aria-label="label"
    @keydown.enter="(e:KeyboardEvent)=>{if(!e.isComposing && e.keyCode!==229){e.preventDefault();commit()}}"
    @keydown.esc.prevent.stop="cancel"
    @blur="commit"
  />
</template>
