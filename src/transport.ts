import { Channel } from "@tauri-apps/api/core";
import type { ChatTransport, UIMessage, UIMessageChunk } from "ai";
import { type AppError, commands, type StreamEvent } from "./bindings";

function lastUserText(messages: UIMessage[]): string {
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i];
    if (m.role !== "user") continue;
    return m.parts
      .filter((p) => p.type === "text")
      .map((p) => p.text)
      .join("");
  }
  return "";
}

export function errorText(error: AppError | unknown): string {
  if (typeof error === "object" && error && "kind" in error) {
    const e = error as AppError;
    return "message" in e ? String(e.message) : e.kind;
  }
  return error instanceof Error ? error.message : String(error);
}

export class TauriChatTransport implements ChatTransport<UIMessage> {
  constructor(
    private getConversationId: () => string,
    private onTitle?: (title: string) => void,
  ) {}

  async sendMessages({
    messages,
    abortSignal,
  }: {
    messages: UIMessage[];
    abortSignal?: AbortSignal;
  }): Promise<ReadableStream<UIMessageChunk>> {
    const requestId = crypto.randomUUID();
    const text = lastUserText(messages);
    const conversationId = this.getConversationId();
    const onTitle = this.onTitle;

    return new ReadableStream<UIMessageChunk>({
      start: async (controller) => {
        const channel = new Channel<StreamEvent>();
        let textId: string | undefined;
        let reasoningId: string | undefined;
        let closed = false;

        const closeParts = () => {
          if (reasoningId) {
            controller.enqueue({ type: "reasoning-end", id: reasoningId });
            reasoningId = undefined;
          }
          if (textId) {
            controller.enqueue({ type: "text-end", id: textId });
            textId = undefined;
          }
        };

        const finish = (reason: "stop" | "other") => {
          if (closed) return;
          closed = true;
          closeParts();
          controller.enqueue({ type: "finish", finishReason: reason });
          controller.close();
        };

        const fail = (message: string) => {
          if (closed) return;
          closed = true;
          controller.error(new Error(message));
        };

        const cancel = () => {
          void commands.cancelMessage(requestId);
          finish("other");
        };
        if (abortSignal?.aborted) return cancel();
        abortSignal?.addEventListener("abort", cancel, { once: true });

        channel.onmessage = (event) => {
          if (closed) return;
          switch (event.event) {
            case "textDelta":
              if (reasoningId) {
                controller.enqueue({ type: "reasoning-end", id: reasoningId });
                reasoningId = undefined;
              }
              if (!textId) {
                textId = crypto.randomUUID();
                controller.enqueue({ type: "text-start", id: textId });
              }
              controller.enqueue({
                type: "text-delta",
                id: textId,
                delta: event.text,
              });
              break;

            case "reasoningDelta":
              if (!reasoningId) {
                reasoningId = crypto.randomUUID();
                controller.enqueue({
                  type: "reasoning-start",
                  id: reasoningId,
                });
              }
              controller.enqueue({
                type: "reasoning-delta",
                id: reasoningId,
                delta: event.text,
              });
              break;

            case "reasoningDone":
              if (reasoningId) {
                controller.enqueue({ type: "reasoning-end", id: reasoningId });
                reasoningId = undefined;
              }
              break;

            case "toolCall": {
              closeParts();
              let input: unknown = event.arguments;
              try {
                input = JSON.parse(event.arguments);
              } catch {
                // keep the raw string
              }
              controller.enqueue({
                type: "tool-input-start",
                toolCallId: event.id,
                toolName: event.name,
              });
              controller.enqueue({
                type: "tool-input-available",
                toolCallId: event.id,
                toolName: event.name,
                input,
              });
              break;
            }

            case "toolResult":
              if (event.isError) {
                controller.enqueue({
                  type: "tool-output-error",
                  toolCallId: event.id,
                  errorText: event.result,
                });
              } else {
                controller.enqueue({
                  type: "tool-output-available",
                  toolCallId: event.id,
                  output: event.result,
                });
              }
              break;

            case "titleUpdated":
              onTitle?.(event.title);
              break;

            case "done":
              finish("stop");
              break;

            case "cancelled":
              finish("other");
              break;

            case "error":
              fail(event.message);
              break;
          }
        };

        try {
          const result = await commands.sendMessage(
            requestId,
            conversationId,
            text,
            channel,
          );
          if (result.status === "error") fail(errorText(result.error));
          else finish("stop"); // no-op if a terminal event already arrived
        } catch (error) {
          fail(errorText(error));
        } finally {
          abortSignal?.removeEventListener("abort", cancel);
        }
      },
    });
  }

  async reconnectToStream(): Promise<ReadableStream<UIMessageChunk> | null> {
    return null;
  }
}
