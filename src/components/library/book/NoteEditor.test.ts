// @vitest-environment happy-dom
import { Editor as Tiptap } from "@tiptap/core";
import { Markdown, MarkdownManager } from "@tiptap/markdown";
import StarterKit from "@tiptap/starter-kit";
import { mount } from "@vue/test-utils";
import { expect, it, vi } from "vitest";
import {
  defineComponent,
  h,
  nextTick,
  onBeforeUnmount,
  type PropType,
  ref,
} from "vue";
import NoteEditor from "./NoteEditor.vue";
import { sourceReason } from "./noteMarkdown";

it.each([
  "$E=mc^2$",
  "$$\nx^2\n$$",
  String.raw`\(x\)`,
  String.raw`\[x\]`,
  "| A | B |\n|---|---|\n| x | y |",
  "```js title=example\nx\n```",
  "~~~ts\nx\n~~~",
  "    code",
  "`code`",
  String.raw`\*literal\*`,
  "- [ ] item",
  "[link](https://example.org)",
  "![image](file)",
  "<i>html</i>",
  "a\r\nb",
])("keeps Markdown syntax in source mode: %s", (text) => {
  expect(sourceReason(text)).toBeTruthy();
});

it.each(["Budget: $5", "[reference]", String.raw`C:\Users\Notes`, "A | B"])(
  "allows plain punctuation to attempt an exact round trip: %s",
  (text) => {
    expect(sourceReason(text)).toBeUndefined();
  },
);

it("avoids per-transaction rich serialization for large notes", () => {
  expect(sourceReason("long note\n".repeat(15_000))).toBeTruthy();
});

// Vitest has no Nuxt UI Vite plugin. Use Tiptap's actual Markdown parser and
// serializer at the UEditor boundary so these fixtures exercise normalization.
const manager = new MarkdownManager({ extensions: [StarterKit] });
const Editor = defineComponent({
  name: "EditorFixture",
  props: {
    modelValue: { type: String, required: true },
    editorProps: Object,
    onMount: {
      type: Function as PropType<
        (event: { editor: { getMarkdown: () => string } }) => void
      >,
      required: true,
    },
  },
  emits: ["update:modelValue"],
  setup(props, { emit, slots }) {
    const doc = manager.parse(props.modelValue);
    const editor = new Tiptap({
      extensions: [StarterKit, Markdown],
      content: doc,
      element: null,
    });
    const mountEditor = {
      getMarkdown: () => editor.getMarkdown(),
      commands: { focus: vi.fn(), setTextSelection: vi.fn() },
      markdown: editor.markdown,
      schema: editor.schema,
      state: editor.state,
    };
    props.onMount({ editor: mountEditor });
    onBeforeUnmount(() => editor.destroy());
    function paste(event: ClipboardEvent) {
      editor.commands.setTextSelection(7);
      mountEditor.state = editor.state;
      props.editorProps?.handleDOMEvents.paste(
        {
          state: editor.state,
          dispatch: (tr: typeof editor.state.tr) =>
            emit("update:modelValue", manager.serialize(tr.doc.toJSON())),
        },
        event,
      );
    }
    return () =>
      h("div", { onPaste: paste }, [
        slots.default?.({ editor }),
        h(
          "button",
          {
            onClick: () =>
              emit("update:modelValue", `${editor.getMarkdown()}!`),
          },
          "Append",
        ),
      ]);
  },
});

async function edit(initial: string) {
  const text = ref(initial);
  const w = mount(
    defineComponent({
      components: { NoteEditor },
      setup: () => ({ text }),
      template: '<NoteEditor v-model="text" />',
    }),
    {
      global: {
        stubs: {
          UEditor: Editor,
          UEditorToolbar: true,
          UButton: { props: ["label"], template: "<button>{{label}}</button>" },
          UTextarea: {
            props: ["modelValue"],
            template:
              '<textarea :value="modelValue" @input="$emit(\'update:modelValue\',$event.target.value)"/>',
          },
        },
      },
    },
  );
  await vi.dynamicImportSettled();
  await nextTick();
  return { w, text };
}

it("keeps untouched rich notes exact and carries edits across mode changes", async () => {
  const original = "# Étude\n\n**力** and *قوة*";
  const { w, text } = await edit(original);
  expect(text.value).toBe(original);
  const buttons = w.findAll("button");
  await buttons.find((b) => b.text() === "Append")?.trigger("click");
  await buttons.find((b) => b.text() === "Markdown")?.trigger("click");
  expect(w.get("textarea").element.value).toBe(`${original}!`);
  await w.get("textarea").setValue("## Updated");
  await w.get("button").trigger("click");
  await vi.dynamicImportSettled();
  expect(w.text()).toContain("Append");
  expect(text.value).toBe("## Updated");
  w.unmount();
});

it.each([
  "Budget: $5",
  "[reference]",
  String.raw`C:\Notes`,
  "x | y",
  "One\nTwo",
  "$$E=mc^2$$",
])(
  "inserts %s at the rich selection without changing adjacent Markdown",
  async (paste) => {
    const { w, text } = await edit("Hello **world**");
    const data = new DataTransfer();
    data.setData("text/plain", paste);
    w.getComponent({ name: "EditorFixture" }).element.dispatchEvent(
      new ClipboardEvent("paste", {
        clipboardData: data,
        bubbles: true,
        cancelable: true,
      }),
    );
    await nextTick();
    const action = w
      .findAll("button")
      .find((button) => button.text() === "Paste in Markdown");
    if (action) await action.trigger("click");
    expect(text.value).toBe(`Hello ${paste}**world**`);
    w.unmount();
  },
);

it("rejects lossy normalization before the first rich edit", async () => {
  const original = "Title\n=====\n\n- first\n  - nested";
  const { w, text } = await edit(original);
  expect(w.get("textarea").element.value).toBe(original);
  expect(text.value).toBe(original);
  expect(w.get("button").attributes("disabled")).toBeDefined();
  w.unmount();
});

it("won't switch a repaired source note back to rich mode while math remains", async () => {
  const { w, text } = await edit("Before\n\n$$x$$");
  await w.get("textarea").setValue("After\n\n$$x$$");
  expect(w.get("button").attributes("disabled")).toBeDefined();
  expect(text.value).toBe("After\n\n$$x$$");
  w.unmount();
});
