import { useLocalStorage } from "@vueuse/core";
import {
  computed,
  type Ref,
  reactive,
  shallowReactive,
  shallowRef,
  watch,
} from "vue";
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

// The native capability lookup is keyed by provider kind and model name, not
// profile or chat. Keep its result through draft promotion and inline edits.
const supported = shallowReactive(new Map<string, Thinking[]>());
function capabilityKey(kind: ProviderKind, model: string) {
  return `${kind}:${model}`;
}
export function effectiveThinkingFor(
  id: string,
  model: ModelRef,
  kind?: ProviderKind,
) {
  const saved = thinkingFor(id, model);
  return saved &&
    kind &&
    supported.get(capabilityKey(kind, model.model))?.includes(saved)
    ? saved
    : null;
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
  const options = computed(() => {
    const name = context.value && model.value?.model;
    return (
      (kind.value && name && supported.get(capabilityKey(kind.value, name))) ||
      []
    );
  });
  const loading = shallowRef(false);
  const fallback = shallowRef(false);
  const unavailable = shallowRef(false);
  watch(
    [kind, () => (context.value ? model.value?.model : undefined)],
    async ([provider, name], _, cleanup) => {
      fallback.value = false;
      unavailable.value = false;
      if (!provider || !name?.trim()) {
        loading.value = false;
        return;
      }
      loading.value = true;
      const key = capabilityKey(provider, name);
      supported.delete(key);
      let current = true;
      cleanup(() => {
        current = false;
      });
      try {
        const choices = await commands.thinkingOptions(provider, name);
        if (current) {
          supported.set(key, choices.levels);
          fallback.value = choices.fallback;
        }
      } catch {
        if (current) unavailable.value = true;
      } finally {
        if (current) loading.value = false;
      }
    },
    // Invalidate the previous model’s choices before another selection can fire.
    { immediate: true, flush: "sync" },
  );

  // Position zero is always Auto, never an explicit "off" request.
  const remembered = computed(() =>
    context.value && model.value
      ? thinkingFor(context.value, model.value)
      : null,
  );
  const effort = computed(() =>
    context.value && model.value
      ? effectiveThinkingFor(context.value, model.value, kind.value)
      : null,
  );
  const position = computed(() =>
    effort.value ? options.value.indexOf(effort.value) + 1 : 0,
  );
  function select(value: number | undefined) {
    const id = context.value;
    const selected = model.value;
    if (!id || !selected || value === undefined) return;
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
  return {
    options,
    position,
    select,
    effort,
    remembered,
    loading,
    unavailable,
    fallback,
  };
}
