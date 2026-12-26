<script setup lang="ts">
import type { EditorProps, EditorToolbarItem } from "@nuxt/ui";
import type { Editor } from "@tiptap/core";
import { ref } from "vue";
import { sourceReason } from "./noteMarkdown";

const markdown = defineModel<string>({ required: true });
const props = defineProps<{ offset?: number }>();
const emit = defineEmits<{
  source: [offset?: number, paste?: string];
  mismatch: [];
}>();
let mounted: Editor | undefined;
const pendingPaste = ref<{ text: string; start: number; end: number }>();
function focus() {
  if (mounted && !mounted.isDestroyed)
    mounted.commands.focus(null, {
      scrollIntoView: props.offset !== undefined,
    });
}
defineExpose({ focus });

// Locate a selection in the original source, not getText(), whose formatting
// and block boundaries differ. The temporary transaction is never dispatched.
function sourcePosition(editor: Editor, position: number) {
  const { state, markdown: manager } = editor;
  if (!manager) return;
  const marker = `Pippo${crypto.randomUUID()}End`;
  const marked = manager.serialize(
    state.tr.insertText(marker, position, position).doc.toJSON(),
  );
  const at = marked.indexOf(marker);
  if (at >= 0 && marked.replace(marker, "") === markdown.value) return at;
}
function richPosition(editor: Editor, offset: number) {
  // Match text runs in reading order. Delimiters resolve to the nearest run.
  let source = 0;
  let nearest = 1;
  editor.state.doc.descendants((node, pos) => {
    if (source > offset || !node.text) return;
    const start = markdown.value.indexOf(node.text, source);
    if (start < 0) return;
    nearest = pos + Math.min(node.text.length, Math.max(0, offset - start));
    source = start + node.text.length;
  });
  return nearest;
}
function switchMode() {
  if (!mounted) return;
  emit("source", sourcePosition(mounted, mounted.state.selection.from));
}
function pasteSource() {
  if (!pendingPaste.value) return;
  const { start, end, text } = pendingPaste.value;
  markdown.value =
    markdown.value.slice(0, start) + text + markdown.value.slice(end);
  emit("source", start + text.length);
}
// Each note and source-mode switch gets a fresh editor. Don't feed serialized
// edits back into UEditor: its model watcher would serialize the document again.
const initial = markdown.value;
let ready = false;
const checkMarkdown: EditorProps["onMount"] = ({ editor }) => {
  ready = editor.getMarkdown() === initial;
  if (!ready) return emit("mismatch");
  mounted = editor;
  if (props.offset !== undefined)
    editor.commands.setTextSelection(richPosition(editor, props.offset));
  focus();
};

function onEdit(value: string) {
  pendingPaste.value = undefined;
  if (ready) markdown.value = value;
}

const editorProps: EditorProps["editorProps"] = {
  handleDOMEvents: {
    paste(view, event) {
      const text = event.clipboardData?.getData("text/plain");
      if (!text || !mounted?.markdown || !ready) return false;
      event.preventDefault();
      const { from, to } = view.state.selection;
      const { doc } = view.state;
      const all = from <= 1 && to >= doc.content.size - 1;
      const start = all ? 0 : sourcePosition(mounted, from);
      const end = all
        ? markdown.value.length
        : from === to
          ? start
          : sourcePosition(mounted, to);
      if (
        start === undefined ||
        end === undefined ||
        (!all &&
          from !== to &&
          !view.state.selection.$from.sameParent(view.state.selection.$to))
      ) {
        // This selection spans a structural boundary. Don't guess which
        // Markdown delimiters to remove on the user's behalf.
        emit("source", start, text);
        return true;
      }
      const candidate =
        markdown.value.slice(0, start) + text + markdown.value.slice(end);
      if (!sourceReason(candidate) && !/[\n\r]/.test(text)) {
        const tr = view.state.tr.insertText(text);
        const manager = mounted.markdown;
        if (
          manager.serialize(tr.doc.toJSON()) === candidate &&
          tr.doc.eq(mounted.schema.nodeFromJSON(manager.parse(candidate)))
        ) {
          view.dispatch(tr.scrollIntoView());
          return true;
        }
      }
      if (
        sourceReason(text) &&
        markdown.value &&
        (start !== 0 || end !== markdown.value.length)
      ) {
        pendingPaste.value = { start, end, text };
      } else {
        markdown.value = candidate;
        emit("source", start + text.length);
      }
      return true;
    },
  },
};

const items: EditorToolbarItem[][] = [
  [
    {
      kind: "mark",
      mark: "bold",
      icon: "i-lucide-bold",
      tooltip: { text: "Bold" },
    },
    {
      kind: "mark",
      mark: "italic",
      icon: "i-lucide-italic",
      tooltip: { text: "Italic" },
    },
  ],
  [
    {
      kind: "heading",
      level: 2,
      icon: "i-lucide-heading-2",
      tooltip: { text: "Heading" },
    },
    {
      kind: "bulletList",
      icon: "i-lucide-list",
      tooltip: { text: "Bulleted list" },
    },
    {
      kind: "orderedList",
      icon: "i-lucide-list-ordered",
      tooltip: { text: "Numbered list" },
    },
    {
      kind: "blockquote",
      icon: "i-lucide-text-quote",
      tooltip: { text: "Quote" },
    },
  ],
];
</script>

<template>
  <UEditor
    v-slot="{ editor }"
    :model-value="initial"
    content-type="markdown"
    :editor-props="editorProps"
    :starter-kit="{ link: false, underline: false, codeBlock: false, trailingNode: false }"
    :image="false"
    :mention="false"
    :enable-input-rules="['bold', 'italic', 'heading', 'bulletList', 'orderedList', 'blockquote']"
    :enable-paste-rules="false"
    :on-mount="checkMarkdown"
    placeholder="Write your notes…"
    aria-label="Note content"
    aria-multiline="true"
    class="h-full min-h-0 overflow-y-auto"
    :ui="{ base: 'min-h-28 scroll-mt-16 py-4 sm:px-0' }"
    @update:model-value="onEdit"
  >
    <div
      class="sticky top-0 z-10 flex flex-wrap items-center justify-between gap-1 border-b border-default bg-default py-1"
    >
      <UEditorToolbar
        :editor="editor"
        :items="items"
        size="xs"
        class="flex-wrap"
      />
      <UButton
        v-if="pendingPaste"
        label="Paste in Markdown"
        size="xs"
        variant="soft"
        @click="pasteSource"
      />
      <UButton
        label="Markdown"
        size="xs"
        color="neutral"
        variant="ghost"
        icon="i-lucide-file-code"
        @click="switchMode"
      />
    </div>
  </UEditor>
</template>
