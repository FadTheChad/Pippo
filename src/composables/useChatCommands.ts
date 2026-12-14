import { computed, type Ref, ref, useId, watch } from "vue";
import {
  type CommandContext,
  type CommandId,
  matchCommands,
  parseSlash,
} from "../lib/commands";
export function useChatCommands(
  input: Ref<string>,
  context: () => CommandContext,
  execute: (id: CommandId) => Promise<void>,
) {
  const listId = `chat-commands-${useId()}`,
    promptFocused = ref(false),
    activeCommand = ref(0),
    dismissed = ref(false);
  const query = computed(() => parseSlash(input.value));
  const matches = computed(() =>
    query.value === null ? [] : matchCommands(query.value, context()),
  );
  const menuOpen = computed({
    get: () =>
      promptFocused.value && !dismissed.value && !!matches.value.length,
    set: (v: boolean) => (dismissed.value = !v),
  });
  watch([input, promptFocused], () => (dismissed.value = false));
  watch(matches, () => (activeCommand.value = 0));
  async function selectCommand(id: CommandId) {
    if (!menuOpen.value || !matches.value.some((m) => m.id === id)) return;
    input.value = "";
    await execute(id);
  }
  function onCommandKey(event: KeyboardEvent) {
    if (
      !(event.target instanceof HTMLTextAreaElement) ||
      !menuOpen.value ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey
    )
      return;
    const count = matches.value.length;
    if (event.key === "ArrowDown")
      activeCommand.value = (activeCommand.value + 1) % count;
    else if (event.key === "ArrowUp")
      activeCommand.value = (activeCommand.value + count - 1) % count;
    else if (event.key === "Enter") {
      const item = matches.value[activeCommand.value];
      if (item) void selectCommand(item.id);
    } else if (event.key === "Escape") menuOpen.value = false;
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
  return {
    listId,
    promptFocused,
    activeCommand,
    query,
    matches,
    menuOpen,
    onCommandKey,
    selectCommand,
  };
}
