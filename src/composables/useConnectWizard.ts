import { ref } from "vue";

const open = ref(false);
const conversationId = ref<string>();
let origin: (() => HTMLElement | null) | undefined;

function start(id?: string, returnTo?: () => HTMLElement | null) {
  origin = returnTo;
  conversationId.value = id;
  open.value = true;
}

// A saved connection replaces the launch button with a model picker.
function returnTarget() {
  const target = origin?.() ?? null;
  origin = undefined;
  return target;
}

export function useConnectWizard() {
  return { open, conversationId, start, returnTarget };
}
