import { onScopeDispose, type Ref, shallowRef, watch } from "vue";

type MessageJump = { conversationId: string; messageId: string };

const pending = shallowRef<MessageJump | null>(null);

/** Requests a restored/search result chat to reveal one persisted message. */
export function requestMessageJump(conversationId: string, messageId: string) {
  pending.value = { conversationId, messageId };
}

/** Allow the chat to restore its saved position before revealing the search hit. */
export function useMessageJump(
  id: Readonly<Ref<string | null>>,
  ready: Readonly<Ref<boolean>>,
  viewport: Readonly<Ref<HTMLElement | null>>,
  dockHeight: Readonly<Ref<number>>,
) {
  // UChatMessages schedules a second initial scroll after mount. Suppress it
  // when this conversation was opened at an explicit search destination.
  const initialJump = !!id.value && pending.value?.conversationId === id.value;
  let clearHighlight: (() => void) | undefined;
  onScopeDispose(() => clearHighlight?.());
  watch(
    [pending, id, ready, viewport],
    ([jump, chat, mounted, el], _, cleanup) => {
      if (!jump || jump.conversationId !== chat || !mounted || !el) return;
      let frame = requestAnimationFrame(() => {
        frame = requestAnimationFrame(() => {
          const message = el.querySelector<HTMLElement>(
            `[data-message-id="${CSS.escape(jump.messageId)}"]`,
          );
          pending.value = null;
          if (!message) return;
          const rect = message.getBoundingClientRect();
          const room = el.clientHeight - dockHeight.value;
          el.scrollTop +=
            rect.top -
            el.getBoundingClientRect().top -
            Math.max(16, (room - rect.height) / 2);
          clearHighlight?.();
          message.setAttribute("data-search-hit", "");
          const timer = setTimeout(() => clearHighlight?.(), 1600);
          clearHighlight = () => {
            clearTimeout(timer);
            message.removeAttribute("data-search-hit");
            clearHighlight = undefined;
          };
        });
      });
      cleanup(() => cancelAnimationFrame(frame));
    },
    { flush: "post", immediate: true },
  );
  return initialJump;
}
