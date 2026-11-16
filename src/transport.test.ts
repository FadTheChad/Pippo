import { describe, expect, it } from "vitest";
import type { StreamEvent } from "./bindings";
import {
  ChatError,
  createChunkMapper,
  errorText,
  toChatError,
} from "./transport";

function run(events: StreamEvent[]) {
  let n = 0;
  const mapper = createChunkMapper("asst-1", () => `id${++n}`);
  const chunks = [...mapper.start()];
  let last: ReturnType<typeof mapper.push> | undefined;
  for (const e of events) {
    last = mapper.push(e);
    chunks.push(...last.chunks);
  }
  return { chunks, last, types: chunks.map((c) => c.type) };
}

describe("createChunkMapper", () => {
  it("starts with the frontend-supplied assistant id", () => {
    expect(run([]).chunks).toEqual([{ type: "start", messageId: "asst-1" }]);
  });

  it("opens a text part once and closes it on done", () => {
    const { types, last } = run([
      { event: "textDelta", text: "a" },
      { event: "textDelta", text: "b" },
      { event: "done" },
    ]);
    expect(types).toEqual([
      "start",
      "text-start",
      "text-delta",
      "text-delta",
      "text-end",
      "finish",
    ]);
    expect(last?.done).toBe(true);
  });

  it("closes reasoning before text starts", () => {
    const { types } = run([
      { event: "reasoningDelta", text: "hm" },
      { event: "textDelta", text: "hi" },
    ]);
    expect(types).toEqual([
      "start",
      "reasoning-start",
      "reasoning-delta",
      "reasoning-end",
      "text-start",
      "text-delta",
    ]);
  });

  it("closes open parts before a tool call and parses its input", () => {
    const { chunks } = run([
      { event: "textDelta", text: "x" },
      { event: "toolCall", id: "t1", name: "run", arguments: '{"a":1}' },
      { event: "toolResult", id: "t1", result: "ok", isError: false },
      { event: "textDelta", text: "y" },
    ]);
    expect(chunks.map((c) => c.type)).toEqual([
      "start",
      "text-start",
      "text-delta",
      "text-end",
      "tool-input-start",
      "tool-input-available",
      "tool-output-available",
      "text-start",
      "text-delta",
    ]);
    expect(chunks[5]).toMatchObject({ input: { a: 1 } });
    expect(chunks[7]).toMatchObject({ id: "id2" });
  });

  it("keeps unparsable tool arguments raw and maps tool errors", () => {
    const { chunks } = run([
      { event: "toolCall", id: "t1", name: "run", arguments: "{oops" },
      { event: "toolResult", id: "t1", result: "boom", isError: true },
    ]);
    expect(chunks[2]).toMatchObject({ input: "{oops" });
    expect(chunks[3]).toEqual({
      type: "tool-output-error",
      toolCallId: "t1",
      errorText: "boom",
    });
  });

  it("returns a typed error and flushes open parts", () => {
    const { types, last } = run([
      { event: "textDelta", text: "x" },
      { event: "error", kind: "provider", message: "rate limited" },
    ]);
    expect(types.at(-1)).toBe("text-end");
    expect(last?.error).toBeInstanceOf(ChatError);
    expect(last?.error?.kind).toBe("provider");
    expect(last?.error?.message).toBe("rate limited");
  });

  it("finishes with 'other' when cancelled", () => {
    const { chunks } = run([{ event: "cancelled" }]);
    expect(chunks.at(-1)).toEqual({ type: "finish", finishReason: "other" });
  });
});

describe("errors", () => {
  it("maps AppError rejections to ChatError", () => {
    const e = toChatError({ kind: "notConfigured" });
    expect(e.kind).toBe("notConfigured");
    expect(e.message).toBe("No AI provider is configured yet.");
    expect(toChatError({ kind: "database", message: "locked" }).message).toBe(
      "locked",
    );
  });

  it("falls back to unknown for odd values", () => {
    expect(toChatError({ kind: "weird" }).kind).toBe("unknown");
    expect(toChatError(new Error("x")).kind).toBe("unknown");
    expect(errorText("plain")).toBe("plain");
  });
});
