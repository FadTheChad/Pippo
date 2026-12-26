<script setup lang="ts">
import type { UIMessage } from "ai";
import {
  type ComponentPublicInstance,
  computed,
  onScopeDispose,
  ref,
} from "vue";
import type { ReplyVersionDto } from "../../bindings";
import { copyTextOf } from "../../lib/messages";
import { notifyError } from "../../lib/notify";

const props = defineProps<{
  message: UIMessage;
  registerMessageRef: (id: string, el: ComponentPublicInstance | null) => void;
  hidden: boolean;
  editable: boolean;
  canRegenerate: boolean;
  versions?: ReplyVersionDto[];
}>();
const emit = defineEmits<{
  edit: [];
  regenerate: [];
  restore: [version: string];
}>();
function register(el: Element | ComponentPublicInstance | null) {
  props.registerMessageRef(props.message.id, el && "$el" in el ? el : null);
}

// Leave the browser's Copy selection and link actions alone. The trigger
// listens on the article; stopping propagation must not cancel the default.
function onContextMenu(event: MouseEvent) {
  if (
    window.getSelection()?.isCollapsed === false ||
    (event.target instanceof Element &&
      event.target.closest("a, input, textarea, [contenteditable]"))
  ) {
    event.stopImmediatePropagation();
  }
}

const user = computed(() => props.message.role === "user");
const text = computed(() => copyTextOf(props.message));
const copied = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
async function copy() {
  try {
    await navigator.clipboard.writeText(text.value);
    copied.value = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied.value = false), 1500);
  } catch (e) {
    notifyError("Could not copy", e);
  }
}
onScopeDispose(() => clearTimeout(timer));

const actions = computed(() => {
  const items = [
    {
      label: copied.value ? "Message copied" : "Copy message",
      icon: copied.value ? "i-lucide-check" : "i-lucide-copy",
      disabled: !text.value,
      onSelect: () => {
        void copy();
      },
    },
  ];
  if (props.editable)
    items.push({
      label: "Edit and resend",
      icon: "i-lucide-pencil",
      disabled: false,
      onSelect: () => emit("edit"),
    });
  if (props.canRegenerate)
    items.push({
      label: "Regenerate response",
      icon: "i-lucide-refresh-cw",
      disabled: false,
      onSelect: () => emit("regenerate"),
    });
  return items;
});
const history = computed(() => {
  const versions = props.versions;
  if (!versions?.length) return;
  const time = new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "medium",
  });
  return {
    label: "Restore a reply version",
    icon: "i-lucide-history",
    children: versions.map(({ id, createdAt }, i) => ({
      label: `${versions.length - i} · ${time.format(createdAt)}`,
      onSelect: () => emit("restore", id),
    })),
  };
});
const menu = computed(() => {
  if (props.hidden) return [];
  return history.value ? [...actions.value, history.value] : actions.value;
});
</script>
<template>
  <UContextMenu
    :items="menu"
    :disabled="hidden"
    :content="{onCloseAutoFocus:e=>e.preventDefault()}"
  >
    <UChatMessage
      :ref="register"
      :data-message-id="message.id"
      v-bind="message"
      :side="user ? 'right' : 'left'"
      :variant="user ? 'soft' : 'naked'"
      :ui="{
        body: user ? 'min-w-16' : undefined,
        content: user ? 'min-h-10 rounded-2xl px-4 py-2.5' : undefined,
        actions: 'group-focus-within/message:opacity-100',
      }"
      @contextmenu.capture="onContextMenu"
    >
      <template #content><slot /></template>
      <template #actions>
        <div v-if="!hidden" class="flex items-center gap-1">
          <UDropdownMenu v-if="history" :items="history.children">
            <UTooltip :text="history.label">
              <UButton
                color="neutral"
                variant="ghost"
                size="xs"
                :icon="history.icon"
                :aria-label="history.label"
                class="compact-action"
              />
            </UTooltip>
          </UDropdownMenu>
          <UTooltip
            v-for="(action, index) in actions"
            :key="index"
            :text="action.label"
            disable-closing-trigger
          >
            <UButton
              :icon="action.icon"
              color="neutral"
              variant="ghost"
              size="xs"
              :aria-label="action.label"
              :disabled="action.disabled"
              class="compact-action"
              @click="action.onSelect"
            />
          </UTooltip>
          <span role="status" class="sr-only">{{
            copied ? 'Message copied' : ''
          }}</span>
        </div>
      </template>
    </UChatMessage>
  </UContextMenu>
</template>
