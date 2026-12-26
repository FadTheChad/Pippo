import type { Channel } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ref } from "vue";
import { commands, type StreamEvent } from "../bindings";
import { textOf } from "../lib/messages";
import { useChatModel } from "./useChatModel";
import { useChatSessions } from "./useChatSessions";
import { useDrafts } from "./useDrafts";

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class<T> {
    onmessage: (event: T) => void = () => undefined;
  },
}));

vi.mock("../bindings", () => ({
  commands: {
    getMessages: vi.fn(),
    restoreProject: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    sendMessage: vi.fn(),
    cancelMessage: vi.fn(),
    replyVersions: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    restoreReply: vi.fn(),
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
  const picking = ref(false);
  return {
    useChatModel: () => ({
      model: computed(() => defaultModel.value),
      picking,
      usable: computed(() => !picking.value && !!defaultModel.value.model),
      remember: vi.fn(),
    }),
  };
});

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
const exchange = [user, assistant];
const older = { id: "old", createdAt: 1700000000000 };
const latest = { id: "latest", createdAt: 1700000000010 };
const replyVersions = vi.mocked(commands.replyVersions);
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

function failStream() {
  const error = { kind: "provider" as const, message: "offline" };
  channel?.onmessage({ event: "error", ...error });
  finishSend?.({ status: "error", error });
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
  it.each([
    { name: "an empty chat", stored: [] },
    { name: "a chat with an earlier reply", stored: exchange },
  ])(
    "keeps the same unpersisted request after repeated failures in $name",
    async ({ stored }) => {
      getMessages.mockResolvedValue({ status: "ok", data: stored });
      s.retain("c1");
      const session = s.session("c1");
      await session.load();
      session.submit("new question");
      await until(() => !!channel);
      const { userMessageId } = sendMessage.mock.calls[0][0];
      failStream();
      await until(() => !session.locked.value);

      for (const count of [2, 3]) {
        expect(session.messages.value.map(textOf)).toEqual([
          ...stored.map((m) => m.parts[0].text),
          "new question",
        ]);
        const retry = session.retry();
        await until(() => sendMessage.mock.calls.length === count);
        expect(sendMessage.mock.calls[count - 1][0]).toMatchObject({
          userMessageId,
          text: "new question",
          replace: true,
        });
        if (count === 2) failStream();
        else finishStream();
        await retry;
      }
      expect(session.messages.value.slice(-2).map(textOf)).toEqual([
        "new question",
        "hi",
      ]);
      expect(session.retry()).toBeUndefined();
    },
  );

  it("retries an edit with the attempted text while preserving the stored exchange on failure", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const edit = session.resend(session.messages.value[0], "edited");
    await until(() => !!channel);
    channel?.onmessage({ event: "textDelta", text: "unfinished" });
    failStream();
    await edit;
    expect(session.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    const retry = session.retry();
    await until(() => sendMessage.mock.calls.length === 2);
    expect(sendMessage.mock.calls[1][0]).toMatchObject({
      userMessageId: user.id,
      text: "edited",
      replace: true,
    });
    failStream();
    await retry;
    expect(session.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    session.clearError();
    expect(session.retry()).toBeUndefined();
  });

  it("keeps a failed edit and its partial reply independent of the next draft after reopening", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const live = s.session("c1");
    await live.load();
    const edit = live.resend(live.messages.value[0], "new wording");
    await until(() => !!channel);
    useDrafts().set("c1", "a different draft");
    s.release("c1");
    channel?.onmessage({ event: "textDelta", text: "first paragraph" });
    failStream();
    await edit;
    await until(() => !s.peek("c1"));
    s.retain("c1");
    const reopened = s.session("c1");
    await reopened.load();
    expect(reopened.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    expect(reopened.failedAttempt.value?.parts).toEqual([
      { type: "text", text: "new wording" },
    ]);
    expect(reopened.failedPartial.value).toBe("first paragraph");
    expect(reopened.error.value?.message).toBe("offline");
    expect(reopened.submit("a different draft")).toBe(false);
    expect(useDrafts().get("c1")).toBe("a different draft");
    useDrafts().forget("c1");
    const retry = reopened.retry();
    await until(() => sendMessage.mock.calls.length === 2);
    expect(sendMessage.mock.calls[1][0].text).toBe("new wording");
    finishStream();
    await retry;
    s.release("c1");
    const done = s.session("c1");
    await done.load();
    expect(done.failedAttempt.value).toBeUndefined();
    expect(done.failedPartial.value).toBeUndefined();
  });

  it("restores a rejected first question and only discards the unsaved turn", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    await s.send("c1", "not inserted");
    await until(() => !!channel);
    failStream();
    await until(() => !s.peek("c1"));
    const reopened = s.session("c1");
    await reopened.load();
    expect(reopened.messages.value.map(textOf)).toEqual([
      "question",
      "original",
      "not inserted",
    ]);
    expect(reopened.canResend(reopened.messages.value[0])).toBe(false);
    expect(reopened.canResend(reopened.messages.value[2])).toBe(true);
    reopened.clearError();
    expect(reopened.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    expect(reopened.canSubmit.value).toBe(true);
  });

  it("keeps the native partial reply once and retries its original question", async () => {
    s.retain("c1");
    const live = s.session("c1");
    await live.load();
    live.submit("question");
    await until(() => !!channel);
    const { userMessageId, assistantMessageId } = sendMessage.mock.calls[0][0];
    getMessages.mockResolvedValue({
      status: "ok",
      data: [
        { ...user, id: userMessageId },
        { ...assistant, id: assistantMessageId },
      ],
    });
    channel?.onmessage({ event: "textDelta", text: "original" });
    failStream();
    await until(() => !live.locked.value);
    expect(live.messages.value.map(textOf)).toEqual(["question", "original"]);
    expect(live.failedPartial.value).toBeUndefined();
    const retry = live.retry();
    await until(() => sendMessage.mock.calls.length === 2);
    expect(sendMessage.mock.calls[1][0]).toMatchObject({
      userMessageId,
      text: "question",
      replace: true,
    });
    finishStream();
    await retry;
    expect(live.messages.value.map(textOf)).toEqual(["question", "hi"]);
  });

  it("does not accept an edit while model selection is pending", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const { picking } = useChatModel("c1");
    picking.value = true;
    try {
      expect(
        session.resend(session.messages.value[0], "edited"),
      ).toBeUndefined();
    } finally {
      picking.value = false;
    }
    const edit = session.resend(session.messages.value[0], "edited");
    await until(() => !!channel);
    expect(sendMessage.mock.calls[0][0].text).toBe("edited");
    finishStream();
    await edit;
    expect(session.messages.value.map(textOf)).toEqual(["edited", "hi"]);
  });

  it("does not let a discarded failed edit erase a saved unanswered question", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: [user] });
    s.retain("c1");
    const live = s.session("c1");
    await live.load();
    const pending = live.resend(live.messages.value[0], "different question");
    await until(() => !!channel);
    failStream();
    await pending;
    live.clearError();
    expect(live.messages.value.map(textOf)).toEqual(["question"]);
    expect(live.canSubmit.value).toBe(true);
  });

  it("forgets a failed attempt even if the chat was deleted after releasing the session", async () => {
    await s.send("c1", "not saved");
    await until(() => !!channel);
    failStream();
    await until(() => !s.peek("c1"));
    s.discard("c1");
    const opened = s.session("c1");
    await opened.load();
    expect(opened.messages.value).toEqual([]);
    expect(opened.failedAttempt.value).toBeUndefined();
  });

  it("reports a reply-version lookup error and recovers on retry", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    replyVersions
      .mockResolvedValueOnce({
        status: "error",
        error: { kind: "database", message: "unavailable" },
      })
      .mockResolvedValueOnce({ status: "ok", data: [older] });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    await until(() => session.versionsError.value === "unavailable");
    session.reloadVersions();
    await until(() => session.versions.value[0]?.id === older.id);
    expect(session.versionsError.value).toBe("");
  });

  it("ignores a late reply-version error for an older exchange", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    const stale = Promise.withResolvers<void>();
    replyVersions
      .mockImplementationOnce(async () => {
        await stale.promise;
        return {
          status: "error",
          error: { kind: "database", message: "stale" },
        };
      })
      .mockResolvedValueOnce({ status: "ok", data: [latest] });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    await until(() => replyVersions.mock.calls.length === 1);
    session.submit("follow-up");
    await until(() => !!channel);
    finishStream();
    await until(() => session.versions.value[0]?.id === latest.id);
    stale.resolve();
    await replyVersions.mock.results[0].value;
    expect(session.versionsError.value).toBe("");
    expect(session.versions.value).toEqual([latest]);
  });

  it("keeps a pending send alive when its last tab closes during load", async () => {
    s.retain("c1");
    const accepted = s.send("c1", "hello");
    s.release("c1");
    expect(await accepted).toBe(true);
    await until(() => !!channel);
    expect(cancelMessage).not.toHaveBeenCalled();
    finishStream();
    await until(() => !s.peek("c1"));
  });

  it("does not send if the conversation was discarded while loading", async () => {
    const loading = Promise.withResolvers<void>();
    getMessages.mockImplementationOnce(async () => {
      await loading.promise;
      return { status: "ok", data: [] };
    });
    const accepted = s.send("c1", "hello");
    s.discard("c1");
    loading.resolve();
    expect(await accepted).toBe(false);
    expect(sendMessage).not.toHaveBeenCalled();
  });

  it("does not start a replacement stopped while the SDK prepares history", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.resend(session.messages.value[0], "edit");
    await Promise.resolve();
    await session.stop();
    await pending;
    expect(sendMessage).not.toHaveBeenCalled();
    expect(cancelMessage).not.toHaveBeenCalled();
    expect(session.locked.value).toBe(false);
    expect(session.failedAttempt.value?.parts).toEqual([
      { type: "text", text: "edit" },
    ]);
    expect(session.failedPartial.value).toBeUndefined();
    expect(session.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
  });

  it("reloads the committed exchange when Stop races a successful replacement", async () => {
    getMessages.mockResolvedValueOnce({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.resend(session.messages.value[0], "edited");
    await until(() => !!channel);
    channel?.onmessage({ event: "textDelta", text: "partial" });
    await session.stop();
    expect(session.locked.value).toBe(true);
    expect(session.stopping.value).toBe(true);
    expect(s.isStreaming("c1")).toBe(true);
    expect(session.canSubmit.value).toBe(false);
    expect(getMessages).toHaveBeenCalledTimes(1);
    channel?.onmessage({ event: "registered" });
    expect(cancelMessage).toHaveBeenCalledTimes(2);
    getMessages.mockResolvedValueOnce({
      status: "ok",
      data: [
        { ...user, parts: [{ type: "text", text: "edited" }] },
        {
          ...assistant,
          id: "committed",
          parts: [{ type: "text", text: "complete" }],
        },
      ],
    });
    finishSend?.({ status: "ok", data: null });
    await pending;
    expect(session.messages.value.map(textOf)).toEqual(["edited", "complete"]);
    expect(session.stopping.value).toBe(false);
    expect(session.reconciling.value).toBe(false);
    expect(session.failedAttempt.value).toBeUndefined();
    expect(session.locked.value).toBe(false);
  });

  it("offers reload instead of staying locked when Stop gets no native response", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.regenerate();
    await until(() => !!channel);
    vi.useFakeTimers();
    try {
      await session.stop();
      await vi.advanceTimersByTimeAsync(11_000);
      await pending;
      expect(session.locked.value).toBe(false);
      expect(session.canSend.value).toBe(false);
      expect(session.loadError.value).toContain("confirm the stop");
      expect(getMessages).toHaveBeenCalledTimes(1);
      channel?.onmessage({ event: "registered" });
      expect(cancelMessage).toHaveBeenCalledTimes(2);
      channel?.onmessage({ event: "cancelled" });
      finishSend?.({ status: "ok", data: null });
      await session.load();
      expect(session.messages.value.map(textOf)).toEqual([
        "question",
        "original",
      ]);
      expect(session.canSend.value).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("reloads on native cancellation even without a local abort", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.regenerate();
    await until(() => !!channel);
    channel?.onmessage({ event: "textDelta", text: "partial version" });
    channel?.onmessage({ event: "cancelled" });
    finishSend?.({ status: "ok", data: null });
    await pending;
    expect(getMessages).toHaveBeenCalledTimes(2);
    expect(session.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    expect(session.failedPartial.value).toBe("partial version");
    const retry = session.retry();
    await until(() => sendMessage.mock.calls.length === 2);
    expect(sendMessage.mock.calls[1][0]).toMatchObject({
      text: "question",
      replace: true,
    });
    finishStream();
    await retry;
    expect(session.failedPartial.value).toBeUndefined();
  });

  it("keeps an unsaved first question retryable across a failed reload", async () => {
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    session.submit("question");
    await until(() => !!channel);
    const attempt = sendMessage.mock.calls[0][0];
    getMessages.mockResolvedValueOnce({
      status: "error",
      error: { kind: "database", message: "busy" },
    });
    failStream();
    await until(() => !session.locked.value);
    expect(session.canSend.value).toBe(false);
    await session.load();
    expect(session.messages.value.map(textOf)).toEqual(["question"]);
    const retry = session.retry();
    await until(() => sendMessage.mock.calls.length === 2);
    expect(sendMessage.mock.calls[1][0].userMessageId).toBe(
      attempt.userMessageId,
    );
    finishStream();
    await retry;
  });

  it("requires a fresh load after an interrupted edit cannot be reconciled", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    const pending = session.resend(session.messages.value[0], "revised");
    await until(() => !!channel);
    getMessages.mockRejectedValueOnce(new Error("offline"));
    failStream();
    await pending;
    expect(session.loadError.value).toBe("offline");
    expect(session.canSend.value).toBe(false);
    expect(session.messages.value.map(textOf)).toEqual([
      "question",
      "original",
    ]);
    await session.load();
    expect(session.canSend.value).toBe(true);
    expect(session.failedAttempt.value?.parts).toEqual([
      { type: "text", text: "revised" },
    ]);
  });

  it("restores the selected version once and refreshes the list for the swapped exchange", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
    replyVersions
      .mockResolvedValueOnce({ status: "ok", data: [older, latest] })
      .mockResolvedValueOnce({
        status: "ok",
        data: [{ id: assistant.id, createdAt: 1 }],
      });
    vi.mocked(commands.restoreReply).mockResolvedValueOnce({
      status: "ok",
      data: [
        { ...user, parts: [{ type: "text", text: "older question" }] },
        {
          ...assistant,
          id: older.id,
          parts: [{ type: "text", text: "older answer" }],
        },
      ],
    });
    s.retain("c1");
    const session = s.session("c1");
    await session.load();
    await until(() => session.versions.value.length === 2);
    await session.restoreReply("not listed");
    const pending = session.restoreReply(older.id);
    await session.restoreReply(latest.id);
    await pending;
    expect(commands.restoreReply).toHaveBeenCalledTimes(1);
    expect(commands.restoreReply).toHaveBeenCalledWith("c1", user.id, older.id);
    expect(session.messages.value.map(textOf)).toEqual([
      "older question",
      "older answer",
    ]);
    await until(() => session.versions.value[0]?.id === assistant.id);
  });

  it("keeps the original exchange after a failed regeneration", async () => {
    getMessages.mockResolvedValue({ status: "ok", data: exchange });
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
    failStream();
    await pending;
    expect(session.messages.value.at(-1)?.parts).toEqual(assistant.parts);
    expect(session.locked.value).toBe(false);
  });
});
