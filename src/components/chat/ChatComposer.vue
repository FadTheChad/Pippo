<script setup lang="ts">
import { useMediaQuery } from "@vueuse/core";
import type { ChatStatus } from "ai";
import { computed, useTemplateRef } from "vue";
import { useChatCommands } from "../../composables/useChatCommands";
import { useLibrary } from "../../composables/useLibrary";
import { useProject } from "../../composables/useProject";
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
  empty: boolean;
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
const { project, restoreError } = useProject(() => props.contextKey);
const contextOnly = computed(
  () =>
    !project.value &&
    !restoreError.value &&
    context.value.library.mode === "off",
);
const short = useMediaQuery("(max-height: 600px)");
const {
  listId,
  promptFocused,
  activeCommand,
  query,
  matches,
  menuOpen,
  selectCommand,
  onCommandKey,
} = useChatCommands(input, () => props.commandContext, props.execute);
function submit() {
  const command = matches.value.find((m) => m.id === query.value);
  if (command) {
    input.value = "";
    void props.execute(command.id);
  } else emit("submit");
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
    v-model:open="menuOpen"
    :modal="false"
    :dismissible="false"
    :content="{side:'top',align:'start',sideOffset:6,onOpenAutoFocus:e=>e.preventDefault(),onCloseAutoFocus:e=>e.preventDefault()}"
    :ui="{content:'w-96 max-w-[calc(100vw-2rem)]'}"
    ><template #anchor>
      <!-- biome-ignore lint/a11y/noStaticElementInteractions: Capture keys from the focused prompt before its Enter handler. -->
      <div @keydown.capture="onCommandKey">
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
          :ui="{body:'items-center gap-2 px-1',base:'px-2 py-1.5 text-base/6',footer:'flex items-center justify-between gap-2 px-1 pt-1'}"
          @submit="submit"
        >
          <template v-if="context.attachment" #header
            ><UButton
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
            ><div class="flex min-w-0 flex-1 flex-wrap items-center gap-1">
              <ModelPicker
                v-model:open="modelOpen"
                :hide-connect="empty"
                :disabled="locked"
                :conversation-id="conversationId??undefined"
              />
              <LibraryScopePicker
                v-if="!contextOnly"
                :context-id="contextKey"
                :disabled="locked"
              />
              <ProjectPicker
                :context-key="contextKey"
                :disabled="locked || starting"
                :context-only="contextOnly"
              >
                <div
                  v-if="books.length"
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
            <div class="flex shrink-0 items-center gap-2">
              <ThinkingPicker
                :conversation-id="conversationId"
                :context-key="contextKey"
                :locked="locked || starting"
              />
              <UChatPromptSubmit
                :status="starting || (status==='error' && (input.trim() || locked || !hasModel)) ? 'ready' : status"
                :disabled="!ready || locked || !input.trim() || !hasModel"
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
