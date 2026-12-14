<script setup lang="ts">
import { onScopeDispose, ref } from "vue";
import { notifyError } from "../../lib/notify";

const props = defineProps<{
  text: string;
  editable: boolean;
  canRegenerate: boolean;
  versions: string[];
}>();
const emit = defineEmits<{
  edit: [];
  regenerate: [];
  restore: [version: string];
}>();
const copied = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
async function copy() {
  try {
    await navigator.clipboard.writeText(props.text);
    copied.value = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied.value = false), 1500);
  } catch (e) {
    notifyError("Could not copy", e);
  }
}
onScopeDispose(() => clearTimeout(timer));
</script>
<template>
  <div class="flex items-center gap-0.5">
    <UDropdownMenu
      v-if="versions.length"
      :items="versions.map((id,i)=>({label:`Previous reply ${versions.length-i}`,onSelect:()=>emit('restore',id)}))"
      ><UButton
        color="neutral"
        variant="ghost"
        size="xs"
        icon="i-lucide-history"
        aria-label="Reply versions"
      /></UDropdownMenu
    >
    <UButton
      :icon="copied?'i-lucide-check':'i-lucide-copy'"
      color="neutral"
      variant="ghost"
      size="xs"
      aria-label="Copy message"
      :disabled="!text"
      @click="copy"
    /><UButton
      v-if="editable"
      icon="i-lucide-pencil"
      color="neutral"
      variant="ghost"
      size="xs"
      aria-label="Edit and resend"
      @click="emit('edit')"
    /><UButton
      v-if="canRegenerate"
      icon="i-lucide-refresh-cw"
      color="neutral"
      variant="ghost"
      size="xs"
      aria-label="Regenerate response"
      @click="emit('regenerate')"
    />
  </div>
</template>
