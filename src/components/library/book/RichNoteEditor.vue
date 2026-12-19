<script setup lang="ts">
import type { EditorProps, EditorToolbarItem } from "@nuxt/ui";
import { notify } from "../../../lib/notify";
import { sourceReason } from "./noteMarkdown";

const markdown = defineModel<string>({ required: true });
const emit = defineEmits<{ source: []; mismatch: [] }>();
// Each note and source-mode switch gets a fresh editor. Don't feed serialized
// edits back into UEditor: its model watcher would serialize the document again.
const initial = markdown.value;
let ready = false;
const checkMarkdown: EditorProps["onMount"] = ({ editor }) => {
  ready = editor.getMarkdown() === initial;
  if (!ready) emit("mismatch");
};

function onEdit(value: string) {
  if (ready) markdown.value = value;
}

const editorProps: EditorProps["editorProps"] = {
  handleDOMEvents: {
    paste(view, event) {
      const text = event.clipboardData?.getData("text/plain");
      if (!text || !sourceReason(text)) return false;
      event.preventDefault();
      const { doc, selection } = view.state;
      const empty =
        doc.childCount === 1 &&
        doc.firstChild?.type.name === "paragraph" &&
        !doc.firstChild.content.size;
      if (
        empty ||
        (selection.from === 1 && selection.to === doc.content.size - 1)
      ) {
        markdown.value = text;
        emit("source");
      } else {
        notify({
          title:
            "Switch to Markdown to paste this text without losing formatting.",
          color: "warning",
        });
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
    :ui="{ base: 'min-h-72 py-4 sm:px-0' }"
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
        label="Markdown"
        size="xs"
        color="neutral"
        variant="ghost"
        icon="i-lucide-file-code"
        @click="emit('source')"
      />
    </div>
  </UEditor>
</template>
