import { computed, type MaybeRefOrGetter, ref, toValue } from "vue";
import { commands, type ModelRef } from "../bindings";
import { isUsable, resolveModel } from "../lib/models";
import { notifyError } from "../lib/notify";
import { useConversations } from "./useConversations";
import { useProviders } from "./useProviders";

const defaultModel = ref<ModelRef | null>(null);

async function loadDefault() {
  const r = await commands.getDefaultModel();
  if (r.status === "error") {
    notifyError("Could not load the default model", r.error);
    return;
  }
  defaultModel.value = r.data;
}

/** Mirrors what the backend stores whenever a model is used or picked. */
function remember(conversationId: string, model: ModelRef) {
  defaultModel.value = model;
  useConversations().setModel(conversationId, model);
}

async function pick(conversationId: string, model: ModelRef) {
  const r = await commands.setConversationModel(conversationId, model);
  if (r.status === "error") {
    notifyError("Could not change the model", r.error);
    return false;
  }
  remember(conversationId, model);
  return true;
}

export function useChatModel(conversationId: MaybeRefOrGetter<string>) {
  const { conversations } = useConversations();
  const { providers } = useProviders();

  const model = computed(() => {
    const id = toValue(conversationId);
    const conversation = conversations.value.find((c) => c.id === id);
    return resolveModel(
      conversation?.model,
      defaultModel.value,
      providers.value,
    );
  });

  return {
    model,
    usable: computed(() => isUsable(model.value)),
    pick: (m: ModelRef) => pick(toValue(conversationId), m),
    remember: (m: ModelRef) => remember(toValue(conversationId), m),
  };
}

export function useDefaultModel() {
  return { defaultModel, loadDefault };
}
