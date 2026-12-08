import { ref } from "vue";

const open = ref(false);
const conversationId = ref<string>();

function start(id?: string) {
  conversationId.value = id;
  open.value = true;
}

export function useConnectWizard() {
  return { open, conversationId, start };
}
