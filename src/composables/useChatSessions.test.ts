import type { Channel } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ref } from "vue";
import { commands, type StreamEvent } from "../bindings";
import { useChatSessions } from "./useChatSessions";

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class<T> {
    onmessage: (event: T) => void = () => undefined;
  },
}));

vi.mock("../bindings", () => ({
  commands: {
    getMessages: vi.fn(),
    sendMessage: vi.fn(),
    cancelMessage: vi.fn(),
    replyVersions: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
  },
}));

vi.mock("../lib/notify", () => ({ notifyError: vi.fn() }));

const conversations = vi.hoisted(() => ({
  applyTitle: vi.fn(),
  touch: vi.fn(),
  setModel: vi.fn(),
}));

vi.mock("./conversationState", () => conversations);

vi.mock("./useProviders", () => ({
  useProviders: () => ({ providers: ref([{ id: "p1" }]) }),
}));

vi.mock("./useChatModel", async () => {
  const { computed, ref } = await import("vue");
  // Default model applies when the conversation has none, as in the picker.
  const defaultModel = ref({ providerId: "p1", model: "m1" });
  return {
    useChatModel: () => ({
      model: computed(() => defaultModel.value),
      usable: computed(() => !!defaultModel.value.model),
      remember: vi.fn(),
    }),
  };
});

const getMessages = vi.mocked(commands.getMessages);
const sendMessage = vi.mocked(commands.sendMessage);
const cancelMessage = vi.mocked(commands.cancelMessage);
type SendResult = Awaited<ReturnType<typeof commands.sendMessage>>;

let channel: Channel<StreamEvent> | undefined;
let finishSend: ((r: SendResult) => void) | undefined;

async function until(check: () => boolean) {
  for (let i = 0; i < 100 && !check(); i++) {
    await new Promise((r) => setTimeout(r, 1));
  }
  expect(check()).toBe(true);
}

function finishStream() {
  channel?.onmessage({ event: "textDelta", text: "hi" });
  channel?.onmessage({ event: "done" });
  finishSend?.({ status: "ok", data: null });
}

describe("useChatSessions", () => {
  const s = useChatSessions();

  beforeEach(() => {
    for (const id of ["c1", "c2"]) s.discard(id);
    vi.clearAllMocks();
    channel = undefined;
    getMessages.mockResolvedValue({ status: "ok", data: [] });
    cancelMessage.mockResolvedValue(undefined);
    sendMessage.mockImplementation(
      (_req, ch) =>
        new Promise((resolve) => {
          channel = ch;
          finishSend = resolve;
        }),
    );
  });

  it("reuses a session while held and disposes it on last release", async () => {
    s.retain("c1");
    s.retain("c1");
    const first = s.session("c1");
    await first.load();
    expect(getMessages).toHaveBeenCalledTimes(1);

    s.release("c1");
    expect(s.session("c1")).toBe(first);
    s.release("c1");
    expect(s.session("c1")).not.toBe(first);
  });

  it("sends without a view and disposes after the stream ends", async () => {
    await s.send("c1", "hello");
    await until(() => s.isStreaming("c1"));
    const live = s.session("c1");
    expect(sendMessage.mock.calls[0][0]).toMatchObject({
      conversationId: "c1",
      text: "hello",
      model: { providerId: "p1", model: "m1" },
    });

    finishStream();
    await until(() => !s.isStreaming("c1"));
    expect(conversations.touch).toHaveBeenCalledWith("c1");
    expect(s.session("c1")).not.toBe(live);
  });

  it("keeps streaming after its last holder releases", async () => {
    s.retain("c1");
    await s.send("c1", "hello");
    await until(() => s.isStreaming("c1"));
    const live = s.session("c1");

    s.release("c1");
    expect(s.session("c1")).toBe(live);
    expect(cancelMessage).not.toHaveBeenCalled();

    finishStream();
    await until(() => !s.isStreaming("c1"));
    expect(live.messages.value.map((m) => m.role)).toEqual([
      "user",
      "assistant",
    ]);
    expect(s.session("c1")).not.toBe(live);
  });

  it("discard stops the stream and drops the session", async () => {
    s.retain("c2");
    await s.send("c2", "hello");
    await until(() => s.isStreaming("c2"));
    const live = s.session("c2");

    s.discard("c2");
    expect(s.isStreaming("c2")).toBe(false);
    await until(() => cancelMessage.mock.calls.length === 1);
    expect(s.session("c2")).not.toBe(live);
  });
  it("keeps the original exchange after a failed regeneration", async () => {
    const user = {
      id: "u",
      role: "user" as const,
      conversationId: "c1",
      createdAt: 1,
      parts: [{ type: "text" as const, text: "question" }],
    };
    const assistant = {
      ...user,
      id: "a",
      role: "assistant" as const,
      parts: [{ type: "text" as const, text: "original" }],
    };
    getMessages.mockResolvedValue({ status: "ok", data: [user, assistant] });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.regenerate();
    await until(() => !!channel);
    expect(sendMessage.mock.calls[0][0]).toMatchObject({
      replace: true,
      userMessageId: "u",
    });
    channel?.onmessage({ event: "textDelta", text: "unfinished" });
    channel?.onmessage({
      event: "error",
      kind: "provider",
      message: "offline",
    });
    finishSend?.({
      status: "error",
      error: { kind: "provider", message: "offline" },
    });
    await pending;
    expect(session.messages.value.at(-1)?.parts).toEqual(assistant.parts);
    expect(session.locked.value).toBe(false);
  });
});
