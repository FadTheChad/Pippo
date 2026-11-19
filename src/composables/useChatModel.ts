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
function remember(conversationId: string | null, model: ModelRef) {
  defaultModel.value = model;
  if (conversationId) useConversations().setModel(conversationId, model);
}

/** Sets the chat's model, or the default for new chats without an id. */
async function pick(conversationId: string | null, model: ModelRef) {
  const r = conversationId
    ? await commands.setConversationModel(conversationId, model)
    : await commands.setDefaultModel(model);
  if (r.status === "error") {
    notifyError("Could not change the model", r.error);
    return false;
  }
  remember(conversationId, model);
  return true;
}

/** The model of a chat, or the default model when there is no chat yet. */
export function useChatModel(
  conversationId: MaybeRefOrGetter<string | null | undefined>,
) {
  const { conversations } = useConversations();
  const { providers } = useProviders();
  const id = () => toValue(conversationId) ?? null;

  const model = computed(() => {
    const current = id();
    const conversation = current
      ? conversations.value.find((c) => c.id === current)
      : undefined;
    return resolveModel(
      conversation?.model,
      defaultModel.value,
      providers.value,
    );
  });

  return {
    model,
    usable: computed(() => isUsable(model.value)),
    pick: (m: ModelRef) => pick(id(), m),
    remember: (m: ModelRef) => remember(id(), m),
  };
}

export function useDefaultModel() {
  return { defaultModel, loadDefault };
}
