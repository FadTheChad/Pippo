import { describe, expect, it } from "vitest";
import type { MessageDto, MessagePart } from "../bindings";
import { copyTextOf, lastWithRole, textOf, toUiMessage } from "./messages";

function dto(
  parts: MessagePart[],
  partial: Partial<MessageDto> = {},
): MessageDto {
  return {
    id: "m1",
    conversationId: "c1",
    role: "assistant",
    parts,
    createdAt: 1,
    ...partial,
  };
}

function tool(partial: Partial<Extract<MessagePart, { type: "tool" }>> = {}) {
  return {
    type: "tool",
    id: "t1",
    name: "run",
    arguments: "{}",
    result: "ok",
    isError: false,
    ...partial,
  } satisfies MessagePart;
}

describe("toUiMessage", () => {
  it("maps a user message to a single text part", () => {
    const m = toUiMessage(
      dto([{ type: "text", text: "hi" }], { role: "user" }),
    );
    expect(m).toEqual({
      id: "m1",
      role: "user",
      parts: [{ type: "text", text: "hi" }],
    });
  });

  it("preserves text-tool-text order", () => {
    const m = toUiMessage(
      dto([
        { type: "text", text: "before" },
        tool({ name: "web_search", arguments: '{"query":"x"}' }),
        { type: "text", text: "after" },
      ]),
    );

    expect(m.parts.map((p) => p.type)).toEqual([
      "text",
      "dynamic-tool",
      "text",
    ]);
    expect(m.parts[1]).toMatchObject({
      toolCallId: "t1",
      toolName: "web_search",
      state: "output-available",
      input: { query: "x" },
      output: "ok",
    });
  });

  it("preserves multiple reasoning and text segments", () => {
    const m = toUiMessage(
      dto([
        { type: "reasoning", text: "first" },
        { type: "text", text: "one" },
        { type: "reasoning", text: "second" },
        { type: "text", text: "two" },
      ]),
    );

    expect(m.parts).toEqual([
      { type: "reasoning", text: "first", state: "done" },
      { type: "text", text: "one" },
      { type: "reasoning", text: "second", state: "done" },
      { type: "text", text: "two" },
    ]);
  });

  it("keeps malformed tool arguments as the raw string", () => {
    const m = toUiMessage(dto([tool({ arguments: "{oops", result: null })]));
    expect(m.parts[0]).toMatchObject({
      input: "{oops",
      state: "input-available",
    });
  });

  it("maps a failed tool call to output-error", () => {
    const m = toUiMessage(dto([tool({ result: "boom", isError: true })]));
    expect(m.parts[0]).toMatchObject({
      state: "output-error",
      errorText: "boom",
    });
  });

  it("maps an empty message to no parts", () => {
    expect(toUiMessage(dto([])).parts).toEqual([]);
  });
});

describe("helpers", () => {
  const list = [
    toUiMessage(dto([{ type: "text", text: "q" }], { id: "a", role: "user" })),
    toUiMessage(dto([{ type: "text", text: "r" }], { id: "b" })),
    toUiMessage(dto([], { id: "c" })),
  ];

  it("textOf joins text parts", () => {
    expect(textOf(list[0])).toBe("q");
  });

  it("keeps paragraph boundaries around internal parts when copying", () => {
    const message = toUiMessage(
      dto([
        { type: "text", text: "before" },
        tool(),
        { type: "text", text: "after" },
      ]),
    );
    expect(textOf(message)).toBe("beforeafter");
    expect(copyTextOf(message)).toBe("before\n\nafter");
  });

  it("does not split adjacent deltas, duplicate existing breaks or copy private reasoning", () => {
    const message = toUiMessage(
      dto([
        { type: "text", text: "**head" },
        { type: "text", text: "ing**\n" },
        { type: "reasoning", text: "private" },
        tool({ arguments: "secret" }),
        { type: "text", text: "\nparagraph" },
      ]),
    );
    expect(copyTextOf(message)).toBe("**heading**\n\nparagraph");
  });

  it("lastWithRole can skip empty messages", () => {
    expect(lastWithRole(list, "assistant")?.id).toBe("c");
    expect(lastWithRole(list, "assistant", true)?.id).toBe("b");
    expect(lastWithRole(list, "user")?.id).toBe("a");
  });
});
