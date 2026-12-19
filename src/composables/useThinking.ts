import { useLocalStorage } from "@vueuse/core";
import { computed, type Ref, reactive, shallowRef, watch } from "vue";
import {
  commands,
  type ModelRef,
  type ProviderKind,
  type Thinking,
} from "../bindings";

type Choices = Record<string, Thinking>;
const saved = useLocalStorage<Record<string, Choices>>(
  "pippo:chat-thinking",
  {},
  { flush: "sync" },
);
const drafts = reactive<Record<string, Choices>>({});
function store(id: string) {
  return id.startsWith("new:") ? drafts : saved.value;
}
function modelKey(model: ModelRef) {
  return JSON.stringify([model.providerId, model.model]);
}

export function thinkingFor(
  conversationId: string,
  model: ModelRef,
): Thinking | null {
  return store(conversationId)[conversationId]?.[modelKey(model)] ?? null;
}

export function hasDraftThinking(key: string) {
  return !!drafts[key];
}

export function promoteThinking(from: string, to: string) {
  const choices = store(from)[from];
  if (choices) {
    store(to)[to] = choices;
    forgetThinking(from);
  }
}

export function forgetThinking(id: string) {
  delete store(id)[id];
}

export function useThinking(
  context: Ref<string | null>,
  model: Ref<ModelRef | null>,
  kind: Ref<ProviderKind | undefined>,
) {
  const options = shallowRef<Thinking[]>([]);
  const loading = shallowRef(false);
  const fallback = shallowRef(false);
  const unavailable = shallowRef(false);
  watch(
    [kind, () => (context.value ? model.value?.model : undefined)],
    async ([provider, name], _, cleanup) => {
      options.value = [];
      fallback.value = false;
      unavailable.value = false;
      if (!provider || !name?.trim()) {
        loading.value = false;
        return;
      }
      loading.value = true;
      let current = true;
      cleanup(() => {
        current = false;
      });
      try {
        const choices = await commands.thinkingOptions(provider, name);
        if (current) {
          options.value = choices.levels;
          fallback.value = choices.fallback;
        }
      } catch {
        if (current) unavailable.value = true;
      } finally {
        if (current) loading.value = false;
      }
    },
    // A slider event must never apply the previous model's stops to a new model.
    { immediate: true, flush: "sync" },
  );

  // Position zero is always Auto, never an explicit "off" request.
  const position = computed(() => {
    const choice =
      context.value && model.value && thinkingFor(context.value, model.value);
    return choice ? options.value.indexOf(choice) + 1 : 0;
  });
  function select(value: number | undefined) {
    const id = context.value;
    const selected = model.value;
    if (!id || !selected || !options.value.length || value === undefined)
      return;
    const chats = store(id);
    const key = modelKey(selected);
    const choices = chats[id];
    if (value === 0) {
      if (!choices?.[key]) return;
      if (Object.keys(choices).length === 1) forgetThinking(id);
      else delete choices[key];
      return;
    }
    const effort = options.value[value - 1];
    if (effort) {
      if (choices) choices[key] = effort;
      else chats[id] = { [key]: effort };
    }
  }
  return { options, position, select, loading, unavailable, fallback };
}
