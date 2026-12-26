import { useIMEGuard } from "@nuxt/ui/composables/useIMEGuard";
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
  disabled: () => boolean = () => false,
) {
  const listId = `chat-commands-${useId()}`,
    promptFocused = ref(false),
    activeCommand = ref(0),
    dismissed = ref(false);
  const query = computed(() => parseSlash(input.value));
  const matches = computed(() =>
    disabled() || query.value === null
      ? []
      : matchCommands(query.value, context()),
  );
  const selected = computed(() =>
    dismissed.value ? undefined : matches.value[activeCommand.value],
  );
  // Clicking the submit button blurs the textarea before form submission.
  // Losing focus hides suggestions; only Escape dismisses interpretation.
  const menuOpen = computed(() => promptFocused.value && !!selected.value);
  watch(input, () => (dismissed.value = false), { flush: "sync" });
  watch(matches, () => (activeCommand.value = 0), { flush: "sync" });
  function selectCommand(id: CommandId) {
    if (dismissed.value || !matches.value.some((m) => m.id === id)) return;
    input.value = "";
    void execute(id);
  }
  function submitCommand() {
    const command = selected.value;
    if (!command) return false;
    selectCommand(command.id);
    return true;
  }
  const { onKeydown, onCompositionEnd } = useIMEGuard((event) => {
    const count = matches.value.length;
    if (event.key === "ArrowDown")
      activeCommand.value = (activeCommand.value + 1) % count;
    else if (event.key === "ArrowUp")
      activeCommand.value = (activeCommand.value + count - 1) % count;
    else dismissed.value = true;
  });
  function onCommandKey(event: KeyboardEvent) {
    if (
      !(event.target instanceof HTMLTextAreaElement) ||
      !["ArrowDown", "ArrowUp", "Escape"].includes(event.key) ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey
    )
      return;
    if (!menuOpen.value) {
      if (
        event.key === "Escape" &&
        (event.isComposing || event.keyCode === 229)
      )
        event.stopPropagation();
      return;
    }
    // Let the IME handle composition keys, not ChatPrompt's Escape blur.
    event.stopPropagation();
    onKeydown(event);
  }
  return {
    listId,
    promptFocused,
    activeCommand,
    selected,
    matches,
    submitCommand,
    onCompositionEnd,
    menuOpen,
    onCommandKey,
    selectCommand,
  };
}
