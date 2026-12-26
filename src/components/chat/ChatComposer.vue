<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import type { ChatStatus } from "ai";
import { computed, useTemplateRef } from "vue";
import { useChatCommands } from "../../composables/useChatCommands";
import { useLibrary } from "../../composables/useLibrary";
import { chatContext, setContext } from "../../composables/useStudyState";
import type { CommandContext, CommandId } from "../../lib/commands";
import ModelPicker from "../ModelPicker.vue";
import SlashCommandMenu from "../SlashCommandMenu.vue";
import LibraryScopePicker from "./LibraryScopePicker.vue";
import ProjectPicker from "./ProjectPicker.vue";
import ThinkingPicker from "./ThinkingPicker.vue";

const props = defineProps<{
  conversationId: string | null;
  contextKey: string;
  commandContext: CommandContext;
  status: ChatStatus;
  ready: boolean;
  locked: boolean;
  hasModel: boolean;
  starting: boolean;
  hideConnect: boolean;
  canRetry: boolean;
  unsaved: boolean;
  settling: string;
  autofocusPrompt: boolean;
  execute: (id: CommandId) => Promise<void>;
}>();
const input = defineModel<string>({ required: true });
const modelOpen = defineModel<boolean>("modelOpen", { required: true });
const emit = defineEmits<{ submit: []; stop: []; retry: [] }>();
const prompt = useTemplateRef<{ textareaRef?: HTMLTextAreaElement | null }>(
  "prompt",
);
const context = computed(() => chatContext(props.contextKey));
const { books } = useLibrary();
const libraryLabel = computed(() => {
  const library = context.value.library;
  if (library.mode === "off") return "";
  if (library.mode === "all") return "All books";
  if (library.books.length !== 1) return `${library.books.length} books`;
  return (
    books.value.find((book) => book.id === library.books[0])?.title ??
    "Selected book"
  );
});
const short = useMediaQuery("(max-height: 600px)");
const {
  listId,
  promptFocused,
  activeCommand,
  selected,
  submitCommand,
  onCompositionEnd,
  matches,
  menuOpen,
  selectCommand,
  onCommandKey,
} = useChatCommands(
  input,
  () => props.commandContext,
  props.execute,
  () => props.locked || !props.ready,
);
const submitStatus = computed<ChatStatus>(() => {
  if (props.starting || props.settling) return "ready";
  if (props.status === "streaming" || props.status === "submitted")
    return props.status;
  return props.canRetry && !input.value.trim() ? "error" : "ready";
});
const disabled = computed(
  () =>
    !props.ready ||
    props.locked ||
    !input.value.trim() ||
    (!selected.value && (!props.hasModel || props.unsaved)),
);
const submitLabel = computed(() => {
  if (props.settling) return props.settling;
  if (props.starting) return "Starting chat…";
  if (submitStatus.value === "error") return "Retry reply";
  if (submitStatus.value === "ready")
    return selected.value?.label ?? "Send message";
  return "Stop reply";
});
function submit() {
  if (!disabled.value && !submitCommand()) emit("submit");
}
function focus(end = false) {
  const el = prompt.value?.textareaRef;
  el?.focus();
  if (el && end) el.setSelectionRange(el.value.length, el.value.length);
}
defineExpose({ focus });
</script>
<template
  ><UPopover
    :open="menuOpen"
    :modal="false"
    :dismissible="false"
    :content="{side:'top',align:'start',sideOffset:6,onOpenAutoFocus:e=>e.preventDefault(),onCloseAutoFocus:e=>e.preventDefault()}"
    :ui="{content:'w-96 max-w-[calc(100vw-2rem)]'}"
    ><template #anchor>
      <!-- biome-ignore lint/a11y/noStaticElementInteractions: Intercept menu arrows and Escape before ChatPrompt blurs. -->
      <div
        class="@container/composer"
        @keydown.capture="onCommandKey"
        @compositionend.capture="onCompositionEnd"
      >
        <UChatPrompt
          ref="prompt"
          v-model="input"
          v-bind="{autofocus:autofocusPrompt}"
          :disabled="!ready"
          variant="naked"
          :rows="1"
          :maxrows="short ? 3 : 8"
          placeholder="Message Pippo…"
          aria-label="Message Pippo"
          aria-autocomplete="list"
          tabindex="0"
          :aria-controls="menuOpen?listId:undefined"
          :aria-activedescendant="menuOpen?`${listId}-${activeCommand}`:undefined"
          @focus="promptFocused=true"
          @blur="promptFocused=false"
          class="prompt-surface rounded-2xl px-3 py-2.5"
          :ui="{body:'items-center gap-2 px-1',base:'px-2 py-1.5 text-base/6',footer:'flex flex-wrap items-center justify-between gap-1.5 px-1 pt-1'}"
          @submit="submit"
        >
          <template v-if="context.attachment || settling || unsaved" #header>
            <p
              v-if="settling || unsaved"
              role="status"
              class="px-2 text-xs text-muted"
            >
              {{
                settling || 'Retry, edit or discard the last attempt to send another message.'
              }}
            </p>
            <UButton
              v-if="context.attachment"
              size="xs"
              variant="ghost"
              color="neutral"
              icon="i-lucide-bookmark"
              trailing-icon="i-lucide-x"
              :aria-label="`Remove source: ${context.attachment.label}`"
              class="max-w-full"
              :disabled="locked"
              @click="setContext(contextKey,{library:context.library})"
              ><span class="truncate">{{
                context.attachment.label
              }}</span></UButton
            ></template
          >
          <template #footer
            ><div
              class="flex min-w-0 flex-1 basis-60 items-center gap-1 @max-md/composer:basis-full"
            >
              <ModelPicker
                v-model:open="modelOpen"
                :hide-connect="hideConnect"
                :disabled="locked"
                :conversation-id="conversationId??undefined"
              />
              <ProjectPicker
                :context-key="contextKey"
                :disabled="locked || starting"
                :library-label="libraryLabel"
              >
                <div
                  v-if="books.length || libraryLabel"
                  class="flex items-center justify-between border-b border-default pb-3"
                >
                  <span class="text-sm font-medium">Library access</span>
                  <LibraryScopePicker
                    :context-id="contextKey"
                    :disabled="locked"
                  />
                </div>
              </ProjectPicker>
            </div>
            <div class="ml-auto flex shrink-0 items-center gap-2">
              <ThinkingPicker
                :conversation-id="conversationId"
                :context-key="contextKey"
                :locked="locked || starting"
              />
              <UChatPromptSubmit
                :status="submitStatus"
                :disabled="disabled"
                :loading="!!settling || starting"
                :title="submitLabel"
                :aria-label="submitLabel"
                class="rounded-md"
                @stop="emit('stop')"
                @reload="emit('retry')"
              />
            </div></template
          >
        </UChatPrompt>
      </div></template
    ><template #content
      ><SlashCommandMenu
        :items="matches"
        :active="activeCommand"
        :list-id="listId"
        @hover="activeCommand=$event"
        @select="selectCommand"
      /></template
    ></UPopover
  ></template
>
