import { computed, type Ref, shallowReactive, shallowRef, watch } from "vue";
import {
  commands,
  type ModelRef,
  type ProviderKind,
  type Thinking,
} from "../bindings";
import { sameModel } from "../lib/models";

// A choice belongs to one chat and the exact profile + model it was made for.
const overrides = shallowReactive(
  new Map<string, { model: ModelRef; effort: Thinking }>(),
);

export function thinkingFor(
  conversationId: string,
  model: ModelRef,
): Thinking | null {
  const choice = overrides.get(conversationId);
  return choice && sameModel(choice.model, model) ? choice.effort : null;
}

export function promoteThinking(from: string, to: string) {
  const choice = overrides.get(from);
  if (choice) {
    overrides.set(to, choice);
    overrides.delete(from);
  }
}

export function forgetThinking(id: string) {
  overrides.delete(id);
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
    if (value === 0) return forgetThinking(id);
    const effort = options.value[value - 1];
    if (effort) overrides.set(id, { model: { ...selected }, effort });
  }
  return { options, position, select, loading, unavailable, fallback };
}
