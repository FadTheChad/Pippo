import type { Channel } from "@tauri-apps/api/core";
import type { UIMessage, UIMessageChunk } from "ai";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { type AppError, commands, type StreamEvent } from "./bindings";
import {
  ChatError,
  createChunkMapper,
  errorText,
  TauriChatTransport,
  toChatError,
} from "./transport";

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class<T> {
    onmessage: (event: T) => void = () => undefined;
  },
}));

vi.mock("./bindings", () => ({
  commands: {
    sendMessage: vi.fn(),
    cancelMessage: vi.fn(),
  },
}));

const sendMessageMock = vi.mocked(commands.sendMessage);
const cancelMessageMock = vi.mocked(commands.cancelMessage);
type SendResult = Awaited<ReturnType<typeof commands.sendMessage>>;
const OK: SendResult = { status: "ok", data: null };
const MODEL = { providerId: "p1", model: "gpt-5.5" };

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function messages(): UIMessage[] {
  return [
    {
      id: "user-1",
      role: "user",
      parts: [{ type: "text", text: "hello" }],
    },
  ];
}

function channel(): Channel<StreamEvent> {
  const call = sendMessageMock.mock.calls.at(-1);
  if (!call) throw new Error("sendMessage was not called");
  return call[1];
}

async function flushMicrotasks() {
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
}

async function collect(stream: ReadableStream<UIMessageChunk>) {
  const reader = stream.getReader();
  const chunks: UIMessageChunk[] = [];
  try {
    while (true) {
      const result = await reader.read();
      if (result.done) return { chunks, error: undefined };
      chunks.push(result.value);
    }
  } catch (error) {
    return { chunks, error: error as unknown };
  }
}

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

  it("preserves text on both sides of reasoning", () => {
    expect(
      run([
        { event: "textDelta", text: "A" },
        { event: "reasoningDelta", text: "B" },
        { event: "textDelta", text: "C" },
      ]).types,
    ).toEqual([
      "start",
      "text-start",
      "text-delta",
      "text-end",
      "reasoning-start",
      "reasoning-delta",
      "reasoning-end",
      "text-start",
      "text-delta",
    ]);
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

  it("keeps every backend kind", () => {
    const kinds = [
      "notConfigured",
      "database",
      "provider",
      "invalid",
      "notFound",
      "channelClosed",
    ] as const satisfies readonly AppError["kind"][];
    for (const kind of kinds) expect(toChatError({ kind }).kind).toBe(kind);
  });

  it("falls back to unknown for odd values", () => {
    expect(toChatError({ kind: "weird" }).kind).toBe("unknown");
    expect(toChatError({ kind: "toString" }).kind).toBe("unknown");
    expect(toChatError(new Error("x")).kind).toBe("unknown");
    expect(errorText("plain")).toBe("plain");
  });
});

describe("TauriChatTransport", () => {
  beforeEach(() => {
    sendMessageMock.mockReset();
    cancelMessageMock.mockReset();
    cancelMessageMock.mockResolvedValue(undefined);
  });

  it("routes private proposals to the originating grant without ending the stream or echoing the diff", async () => {
    const command = deferred<SendResult>();
    sendMessageMock.mockReturnValue(command.promise);
    const reviews = vi.fn();
    const transport = new TauriChatTransport(
      () => "chat",
      () => MODEL,
      undefined,
      () => ({ library: { mode: "off" }, source: null, projectId: "grant" }),
      reviews,
    );
    const stream = await transport.sendMessages({ messages: messages() });
    const change = {
      revision: "v1",
      path: "one.md",
      before: null,
      after: "private content",
    };
    channel().onmessage({ event: "projectReview", change });
    expect(reviews).toHaveBeenCalledWith("grant", change);
    channel().onmessage({ event: "textDelta", text: "Applied." });
    channel().onmessage({ event: "done" });
    command.resolve(OK);
    const chunks = await collect(stream);
    await transport.persisted;
    expect(JSON.stringify(chunks)).not.toContain(change.after);
    expect(JSON.stringify(chunks)).toContain("Applied.");
    expect(reviews).toHaveBeenLastCalledWith("grant", null);
  });
  it("keeps the last provider request separate from earlier tool calls and visible chat chunks", async () => {
    sendMessageMock.mockResolvedValueOnce(OK);
    const usage = vi.fn();
    const transport = new TauriChatTransport(
      () => "chat",
      () => MODEL,
      undefined,
      undefined,
      undefined,
      usage,
    );
    const stream = await transport.sendMessages({ messages: messages() });
    channel().onmessage({
      event: "usage",
      input: 2100,
      output: 48,
      limit: 8000,
    });
    channel().onmessage({
      event: "usage",
      input: 3021,
      output: null,
      limit: null,
    });
    channel().onmessage({ event: "done" });
    expect(usage).toHaveBeenLastCalledWith({
      event: "usage",
      input: 3021,
      output: null,
      limit: null,
    });
    expect(JSON.stringify(await collect(stream))).not.toContain("3021");
    await transport.persisted;
  });

  it("waits for a terminal event after command success and finishes once", async () => {
    const command = deferred<SendResult>();
    sendMessageMock.mockReturnValue(command.promise);
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );
    const stream = await transport.sendMessages({ messages: messages() });
    const reader = stream.getReader();

    expect((await reader.read()).value).toMatchObject({ type: "start" });
    let readSettled = false;
    const nextChunk = reader.read();
    void nextChunk.finally(() => {
      readSettled = true;
    });

    command.resolve(OK);
    await flushMicrotasks();
    expect(readSettled).toBe(false);

    channel().onmessage({ event: "done" });
    await expect(nextChunk).resolves.toMatchObject({
      done: false,
      value: { type: "finish", finishReason: "stop" },
    });
    expect((await reader.read()).done).toBe(true);

    channel().onmessage({ event: "done" });
    channel().onmessage({ event: "cancelled" });
    expect((await reader.read()).done).toBe(true);
    expect(cancelMessageMock).not.toHaveBeenCalled();
  });

  it("delivers every queued delta chunk before a terminal error", async () => {
    sendMessageMock.mockImplementation(async (...args) => {
      const channel = args[1];
      channel.onmessage({ event: "textDelta", text: "partial" });
      channel.onmessage({
        event: "error",
        kind: "provider",
        message: "rate limited",
      });
      return OK;
    });
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );

    const { chunks, error } = await collect(
      await transport.sendMessages({ messages: messages() }),
    );

    expect(chunks.map((chunk) => chunk.type)).toEqual([
      "start",
      "text-start",
      "text-delta",
      "text-end",
    ]);
    expect(chunks[2]).toMatchObject({ delta: "partial" });
    expect(error).toBeInstanceOf(ChatError);
    expect((error as ChatError).kind).toBe("provider");
    expect((error as ChatError).message).toBe("rate limited");
  });

  it("drains deltas and a typed terminal error delivered after an error result", async () => {
    const command = deferred<SendResult>();
    sendMessageMock.mockReturnValue(command.promise);
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );
    const stream = await transport.sendMessages({ messages: messages() });
    const reader = stream.getReader();
    expect((await reader.read()).value).toMatchObject({ type: "start" });

    let readSettled = false;
    const nextChunk = reader.read();
    void nextChunk.finally(() => {
      readSettled = true;
    });
    command.resolve({
      status: "error",
      error: { kind: "provider", message: "rate limited" },
    });
    await flushMicrotasks();
    expect(readSettled).toBe(false);

    channel().onmessage({ event: "textDelta", text: "partial" });
    channel().onmessage({
      event: "error",
      kind: "provider",
      message: "rate limited",
    });

    await expect(nextChunk).resolves.toMatchObject({
      done: false,
      value: { type: "text-start" },
    });
    await expect(reader.read()).resolves.toMatchObject({
      done: false,
      value: { type: "text-delta", delta: "partial" },
    });
    await expect(reader.read()).resolves.toMatchObject({
      done: false,
      value: { type: "text-end" },
    });
    await expect(reader.read()).rejects.toMatchObject({
      name: "ChatError",
      kind: "provider",
      message: "rate limited",
    });
  });

  it("cancels immediately, ignores later events, and does not finish twice", async () => {
    const command = deferred<SendResult>();
    sendMessageMock.mockReturnValue(command.promise);
    const abort = new AbortController();
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );
    const stream = await transport.sendMessages({
      messages: messages(),
      abortSignal: abort.signal,
    });
    const reader = stream.getReader();
    expect((await reader.read()).value).toMatchObject({ type: "start" });

    abort.abort();
    expect(cancelMessageMock).toHaveBeenCalledTimes(1);
    expect(cancelMessageMock).toHaveBeenCalledWith(
      sendMessageMock.mock.calls[0][0].requestId,
    );
    await expect(reader.read()).resolves.toMatchObject({
      done: false,
      value: { type: "finish", finishReason: "other" },
    });
    expect((await reader.read()).done).toBe(true);

    channel().onmessage({ event: "done" });
    command.resolve(OK);
    await flushMicrotasks();
    expect((await reader.read()).done).toBe(true);
    expect(cancelMessageMock).toHaveBeenCalledTimes(1);
  });

  it("finishes a pre-aborted send without starting or cancelling native work", async () => {
    const transport = new TauriChatTransport(
      () => "c",
      () => MODEL,
    );
    const stream = await transport.sendMessages({
      messages: messages(),
      abortSignal: AbortSignal.abort(),
    });
    expect((await collect(stream)).chunks).toMatchObject([
      { type: "start" },
      { type: "finish", finishReason: "other" },
    ]);
    await transport.persisted;
    expect(sendMessageMock).not.toHaveBeenCalled();
    expect(cancelMessageMock).not.toHaveBeenCalled();
  });

  it.each(["abort", "reader"])(
    "replays early %s cancellation once on registration while invoke is stalled",
    async (source) => {
      const command = deferred<SendResult>();
      sendMessageMock.mockReturnValue(command.promise);
      const abort = new AbortController();
      const title = vi.fn();
      const transport = new TauriChatTransport(
        () => "c",
        () => MODEL,
        title,
      );
      const stream = await transport.sendMessages({
        messages: messages(),
        abortSignal: abort.signal,
      });
      const requestId = sendMessageMock.mock.calls[0][0].requestId;
      if (source === "reader") await stream.cancel();
      abort.abort();
      expect(cancelMessageMock.mock.calls).toEqual([[requestId]]);
      const persisted = vi.fn();
      void transport.persisted.then(persisted);
      channel().onmessage({ event: "registered" });
      channel().onmessage({ event: "registered" });
      channel().onmessage({ event: "titleUpdated", title: "late" });
      channel().onmessage({ event: "textDelta", text: "late" });
      expect(cancelMessageMock.mock.calls).toEqual([[requestId], [requestId]]);
      expect(title).not.toHaveBeenCalled();
      const { chunks } = await collect(stream);
      expect(chunks.map((c) => c.type)).toEqual(
        source === "reader" ? [] : ["start", "finish"],
      );
      expect(persisted).not.toHaveBeenCalled();
      channel().onmessage({ event: "cancelled" });
      await transport.persisted;
      command.resolve(OK);
    },
  );

  it("stops a registered request without a first token and ignores abort after completion", async () => {
    const transport = new TauriChatTransport(
      () => "c",
      () => MODEL,
    );
    for (const finished of [false, true]) {
      const command = deferred<SendResult>();
      sendMessageMock.mockReturnValue(command.promise);
      const abort = new AbortController();
      const stream = await transport.sendMessages({
        messages: messages(),
        abortSignal: abort.signal,
      });
      channel().onmessage({ event: "registered" });
      if (finished) channel().onmessage({ event: "done" });
      abort.abort();
      expect((await collect(stream)).chunks).toMatchObject([
        { type: "start" },
        { type: "finish", finishReason: finished ? "stop" : "other" },
      ]);
      command.resolve(OK);
      await transport.persisted;
    }
    expect(cancelMessageMock.mock.calls).toEqual([
      [sendMessageMock.mock.calls[0][0].requestId],
    ]);
  });

  it("preserves typed notConfigured command errors", async () => {
    sendMessageMock.mockImplementation(async (...args) => {
      args[1].onmessage({
        event: "error",
        kind: "notConfigured",
        message: "",
      });
      return {
        status: "error",
        error: { kind: "notConfigured" },
      };
    });
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );

    const { chunks, error } = await collect(
      await transport.sendMessages({ messages: messages() }),
    );

    expect(chunks.map((chunk) => chunk.type)).toEqual(["start"]);
    expect(error).toBeInstanceOf(ChatError);
    expect((error as ChatError).kind).toBe("notConfigured");
    expect((error as ChatError).message).toBe(
      "No AI provider is configured yet.",
    );
  });

  it("sends one request object with the chosen model", async () => {
    sendMessageMock.mockImplementation(async (...args) => {
      args[1].onmessage({ event: "done" });
      return OK;
    });
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );
    await collect(await transport.sendMessages({ messages: messages() }));

    expect(sendMessageMock.mock.calls[0][0]).toMatchObject({
      conversationId: "conversation-1",
      text: "hello",
      userMessageId: "user-1",
      model: MODEL,
    });
  });

  it("refuses to send without a model", async () => {
    for (const model of [null, { providerId: "p1", model: "" }]) {
      const transport = new TauriChatTransport(
        () => "c",
        () => model,
      );
      await expect(
        transport.sendMessages({ messages: messages() }),
      ).rejects.toMatchObject({ kind: "notConfigured" });
    }
    expect(sendMessageMock).not.toHaveBeenCalled();
  });

  it("errors the stream when the IPC invocation rejects", async () => {
    sendMessageMock.mockRejectedValue(new Error("IPC unavailable"));
    const transport = new TauriChatTransport(
      () => "conversation-1",
      () => MODEL,
    );

    const { chunks, error } = await collect(
      await transport.sendMessages({ messages: messages() }),
    );

    expect(chunks.map((chunk) => chunk.type)).toEqual(["start"]);
    expect(error).toBeInstanceOf(ChatError);
    expect((error as ChatError).kind).toBe("unknown");
    expect((error as ChatError).message).toBe("IPC unavailable");
  });
});
