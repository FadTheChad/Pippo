import { Channel } from "@tauri-apps/api/core";
import type { ChatTransport, UIMessage, UIMessageChunk } from "ai";
import {
  type AppError,
  commands,
  type LibraryScope,
  type ModelRef,
  type ProjectChange,
  type StreamEvent,
  type StudySource,
  type Thinking,
} from "./bindings";
import { parseJsonOr } from "./lib/messages";

export type ChatErrorKind = AppError["kind"] | "unknown";

// `satisfies` makes a new backend kind a compile error until it is listed here.
const KNOWN_KINDS = {
  notConfigured: true,
  database: true,
  provider: true,
  invalid: true,
  notFound: true,
  keychain: true,
  io: true,
  channelClosed: true,
} as const satisfies Record<AppError["kind"], true>;
const KIND_SET: ReadonlySet<string> = new Set(Object.keys(KNOWN_KINDS));

const DEFAULT_MESSAGES: Partial<Record<ChatErrorKind, string>> = {
  notConfigured: "No AI provider is configured yet.",
  channelClosed: "The connection to the backend was closed.",
};

export class ChatError extends Error {
  readonly kind: ChatErrorKind;

  constructor(kind: ChatErrorKind, message?: string) {
    super(message || DEFAULT_MESSAGES[kind] || kind);
    this.name = "ChatError";
    this.kind = kind;
  }
}

function normalizeKind(kind: unknown): ChatErrorKind {
  return typeof kind === "string" && KIND_SET.has(kind)
    ? (kind as ChatErrorKind)
    : "unknown";
}

export function toChatError(error: unknown): ChatError {
  if (error instanceof ChatError) return error;
  if (typeof error === "object" && error && "kind" in error) {
    const e = error as { kind: unknown; message?: unknown };
    return new ChatError(
      normalizeKind(e.kind),
      typeof e.message === "string" ? e.message : undefined,
    );
  }
  return new ChatError(
    "unknown",
    error instanceof Error ? error.message : String(error),
  );
}

export function errorText(error: AppError | unknown): string {
  if (typeof error === "object" && error && "kind" in error) {
    return toChatError(error).message;
  }
  return error instanceof Error ? error.message : String(error);
}

export type MapResult = {
  chunks: UIMessageChunk[];
  done?: boolean;
  error?: ChatError;
};

export function createChunkMapper(
  assistantMessageId: string,
  newId: () => string = () => crypto.randomUUID(),
) {
  let textId: string | undefined;
  let reasoningId: string | undefined;

  function endReasoning(out: UIMessageChunk[]) {
    if (!reasoningId) return;
    out.push({ type: "reasoning-end", id: reasoningId });
    reasoningId = undefined;
  }

  function endText(out: UIMessageChunk[]) {
    if (!textId) return;
    out.push({ type: "text-end", id: textId });
    textId = undefined;
  }

  function flush(): UIMessageChunk[] {
    const out: UIMessageChunk[] = [];
    endReasoning(out);
    endText(out);
    return out;
  }

  function finish(reason: "stop" | "other"): UIMessageChunk[] {
    return [...flush(), { type: "finish", finishReason: reason }];
  }

  return {
    start(): UIMessageChunk[] {
      return [{ type: "start", messageId: assistantMessageId }];
    },

    flush,

    finish,

    push(event: StreamEvent): MapResult {
      const out: UIMessageChunk[] = [];
      switch (event.event) {
        case "textDelta":
          endReasoning(out);
          if (!textId) {
            textId = newId();
            out.push({ type: "text-start", id: textId });
          }
          out.push({ type: "text-delta", id: textId, delta: event.text });
          break;

        case "reasoningDelta":
          endText(out);
          if (!reasoningId) {
            reasoningId = newId();
            out.push({ type: "reasoning-start", id: reasoningId });
          }
          out.push({
            type: "reasoning-delta",
            id: reasoningId,
            delta: event.text,
          });
          break;

        case "reasoningDone":
          endReasoning(out);
          break;

        case "toolCall": {
          out.push(...flush());
          // Unparsable arguments stay a raw string.
          const input = parseJsonOr(event.arguments, event.arguments);

          out.push(
            {
              type: "tool-input-start",
              toolCallId: event.id,
              toolName: event.name,
            },
            {
              type: "tool-input-available",
              toolCallId: event.id,
              toolName: event.name,
              input,
            },
          );
          break;
        }

        case "toolResult":
          out.push(
            event.isError
              ? {
                  type: "tool-output-error",
                  toolCallId: event.id,
                  errorText: event.result,
                }
              : {
                  type: "tool-output-available",
                  toolCallId: event.id,
                  output: event.result,
                },
          );
          break;

        case "done":
          return { chunks: finish("stop"), done: true };

        case "cancelled":
          return { chunks: finish("other"), done: true };

        case "error":
          return {
            chunks: flush(),
            error: new ChatError(normalizeKind(event.kind), event.message),
          };

        case "titleUpdated":
          break;
      }
      return { chunks: out };
    },
  };
}

function lastUserMessage(messages: UIMessage[]) {
  for (let i = messages.length - 1; i >= 0; i--) {
    if (messages[i].role === "user") return messages[i];
  }
  return undefined;
}

export class TauriChatTransport implements ChatTransport<UIMessage> {
  persisted: Promise<void> = Promise.resolve();
  constructor(
    private getConversationId: () => string,
    private getModel: () => ModelRef | null,
    private onTitle?: (title: string) => void,
    private getSources: (model: ModelRef) => {
      library: LibraryScope;
      source: StudySource | null;
      projectId?: string | null;
      thinking?: Thinking | null;
    } = () => ({ library: { mode: "off" }, source: null }),
    private review?: (projectId: string, change: ProjectChange | null) => void,
    private onUsage?: (usage: Extract<StreamEvent, { event: "usage" }>) => void,
  ) {}

  async sendMessages({
    messages,
    abortSignal,
    messageId,
  }: {
    messages: UIMessage[];
    abortSignal?: AbortSignal;
    messageId?: string;
  }): Promise<ReadableStream<UIMessageChunk>> {
    const user = lastUserMessage(messages);
    if (!user) throw new ChatError("invalid", "There is no message to send.");
    const model = this.getModel();
    if (!model?.model) throw new ChatError("notConfigured", "Choose a model.");

    const requestId = crypto.randomUUID();
    const assistantMessageId = crypto.randomUUID();
    const text = user.parts
      .map((p) => (p.type === "text" ? p.text : ""))
      .join("");
    const conversationId = this.getConversationId();
    const onTitle = this.onTitle;
    const sources = this.getSources(model);
    const mapper = createChunkMapper(assistantMessageId);

    let controller!: ReadableStreamDefaultController<UIMessageChunk>;
    const chunks: UIMessageChunk[] = [];
    let pullRequested = false;
    let closed = false;
    let streamEnded = false;
    let terminalError: ChatError | undefined;
    let registered = false;
    let stopping = false;
    let returned = false;
    // Safari 16.4 and Chromium 111 don't have Promise.withResolvers.
    let resolvePersisted!: () => void;
    this.persisted = new Promise<void>((resolve) => {
      resolvePersisted = resolve;
    });

    // Enqueue at most one chunk per pull. In particular, error() is only called
    // by a later pull (or while a pull is waiting), after earlier chunks drain.
    const pump = () => {
      if (streamEnded || !pullRequested) return;
      const chunk = chunks.shift();
      if (chunk) {
        pullRequested = false;
        controller.enqueue(chunk);
      } else if (terminalError) {
        streamEnded = true;
        pullRequested = false;
        controller.error(terminalError);
      } else if (closed) {
        streamEnded = true;
        pullRequested = false;
        controller.close();
      }
    };

    const emit = (out: UIMessageChunk[]) => {
      chunks.push(...out);
      pump();
    };

    const close = (error?: ChatError) => {
      closed = true;
      terminalError = error;
      abortSignal?.removeEventListener("abort", cancel);
      if (sources.projectId) this.review?.(sources.projectId, null);
      pump();
    };

    const requestStop = () => {
      void commands
        .cancelMessage(requestId)
        .catch((error) => console.error("Stop failed", error));
    };
    const cancel = () => {
      if (closed) return;
      stopping = true;
      emit(mapper.finish("other"));
      close();
      if (returned) resolvePersisted();
      else requestStop();
    };

    const run = async () => {
      if (abortSignal?.aborted) {
        returned = true;
        cancel();
        return;
      }
      abortSignal?.addEventListener("abort", cancel, { once: true });

      try {
        const channel = new Channel<StreamEvent>();
        channel.onmessage = (event) => {
          // Rust sends terminal events after persistence and registry release.
          // Even after local Stop, this is enough to reload if invoke stalls.
          if (
            event.event === "done" ||
            event.event === "cancelled" ||
            event.event === "error"
          ) {
            stopping = false;
            resolvePersisted();
          }
          if (event.event === "registered") {
            // The first Stop may have arrived before registration. Replay it
            // once, without waiting for a provider delta or the command result.
            if (!registered && stopping && !returned) requestStop();
            registered = true;
            return;
          }
          if (closed) return;
          if (event.event === "usage") {
            this.onUsage?.(event);
            return;
          }
          if (event.event === "projectReview") {
            if (sources.projectId)
              this.review?.(sources.projectId, event.change);
            return;
          }
          if (event.event === "titleUpdated") onTitle?.(event.title);
          const result = mapper.push(event);
          emit(result.chunks);
          if (result.error || result.done) close(result.error);
        };

        await commands.sendMessage(
          {
            requestId,
            conversationId,
            text,
            userMessageId: user.id,
            replace: messageId === user.id,
            ...sources,
            assistantMessageId,
            model,
          },
          channel,
        );
        // Fulfilled AppResult errors also deliver their terminal channel event.
        // Don't truncate queued deltas when invoke beats the channel.
      } catch (error) {
        if (!closed) {
          emit(mapper.flush());
          close(toChatError(error));
        }
      } finally {
        returned = true;
        if (closed) resolvePersisted();
      }
    };

    return new ReadableStream<UIMessageChunk>({
      start(c) {
        controller = c;
        emit(mapper.start());
        void run();
      },
      pull() {
        pullRequested = true;
        pump();
      },
      cancel() {
        streamEnded = true;
        cancel();
      },
    });
  }

  async reconnectToStream(): Promise<ReadableStream<UIMessageChunk> | null> {
    return null;
  }
}
