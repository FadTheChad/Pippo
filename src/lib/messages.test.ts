import { describe, expect, it } from "vitest";
import type { MessageDto } from "../bindings";
import { lastWithRole, textOf, toUiMessage } from "./messages";

function dto(partial: Partial<MessageDto>): MessageDto {
  return {
    id: "m1",
    conversationId: "c1",
    role: "assistant",
    content: "",
    reasoning: null,
    toolCalls: null,
    createdAt: 1,
    ...partial,
  };
}

describe("toUiMessage", () => {
  it("maps a user message to a single text part", () => {
    const m = toUiMessage(dto({ role: "user", content: "hi" }));
    expect(m).toEqual({
      id: "m1",
      role: "user",
      parts: [{ type: "text", text: "hi" }],
    });
  });

  it("orders reasoning, tools, then text", () => {
    const m = toUiMessage(
      dto({
        content: "answer",
        reasoning: "thinking",
        toolCalls: JSON.stringify([
          {
            id: "t1",
            name: "web_search",
            arguments: '{"query":"x"}',
            result: "ok",
          },
        ]),
      }),
    );
    expect(m.parts.map((p) => p.type)).toEqual([
      "reasoning",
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

  it("keeps malformed tool arguments as the raw string", () => {
    const m = toUiMessage(
      dto({
        toolCalls: JSON.stringify([
          { id: "t1", name: "run", arguments: "{oops" },
        ]),
      }),
    );
    expect(m.parts[0]).toMatchObject({ input: "{oops", output: "" });
  });

  it("maps a failed tool call to output-error", () => {
    const m = toUiMessage(
      dto({
        toolCalls: JSON.stringify([
          {
            id: "t1",
            name: "run",
            arguments: "{}",
            result: "boom",
            isError: true,
          },
        ]),
      }),
    );
    expect(m.parts[0]).toMatchObject({
      state: "output-error",
      errorText: "boom",
    });
  });

  it("ignores malformed tool call payloads", () => {
    expect(toUiMessage(dto({ toolCalls: "not json" })).parts).toEqual([]);
    expect(toUiMessage(dto({ toolCalls: '{"a":1}' })).parts).toEqual([]);
  });
});

describe("helpers", () => {
  const list = [
    toUiMessage(dto({ id: "a", role: "user", content: "q" })),
    toUiMessage(dto({ id: "b", role: "assistant", content: "r" })),
    toUiMessage(dto({ id: "c", role: "assistant", content: "" })),
  ];

  it("textOf joins text parts", () => {
    expect(textOf(list[0])).toBe("q");
  });

  it("lastWithRole can skip empty messages", () => {
    expect(lastWithRole(list, "assistant")?.id).toBe("c");
    expect(lastWithRole(list, "assistant", true)?.id).toBe("b");
    expect(lastWithRole(list, "user")?.id).toBe("a");
  });
});
