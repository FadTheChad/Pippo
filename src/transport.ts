import { Channel } from "@tauri-apps/api/core";
import type { ChatTransport, UIMessage, UIMessageChunk } from "ai";
import { commands, type StreamEvent } from "./bindings";

export class TauriChatTransport implements ChatTransport<UIMessage> {
  async sendMessages({
    messages,
  }: {
    messages: UIMessage[];
  }): Promise<ReadableStream<UIMessageChunk>> {
    const lastMessage = messages.at(-1);

    const text =
      lastMessage?.parts
        .filter((part) => part.type === "text")
        .map((part) => part.text)
        .join("") ?? "";

    return new ReadableStream<UIMessageChunk>({
      start: async (controller) => {
        const channel = new Channel<StreamEvent>();

        let textId: string | undefined;
        let reasoningId: string | undefined;

        channel.onmessage = (event) => {
          switch (event.event) {
            case "textDelta": {
              if (!textId) {
                textId = crypto.randomUUID();

                controller.enqueue({
                  type: "text-start",
                  id: textId,
                });
              }

              controller.enqueue({
                type: "text-delta",
                id: textId,
                delta: event.text,
              });

              break;
            }

            case "reasoningDelta": {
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
            }

            case "reasoningDone": {
              if (reasoningId) {
                controller.enqueue({
                  type: "reasoning-end",
                  id: reasoningId,
                });

                reasoningId = undefined;
              }

              break;
            }

            case "toolCallStart": {
              if (textId) {
                controller.enqueue({
                  type: "text-end",
                  id: textId,
                });

                textId = undefined;
              }

              if (reasoningId) {
                controller.enqueue({
                  type: "reasoning-end",
                  id: reasoningId,
                });

                reasoningId = undefined;
              }

              let input: unknown = event.arguments;

              try {
                input = JSON.parse(event.arguments);
              } catch {
                // Keep raw string.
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

            case "toolCallDelta": {
              // No need for this
              break;
            }

            case "toolResult": {
              controller.enqueue({
                type: "tool-output-available",
                toolCallId: event.id,
                output: event.result,
              });

              break;
            }

            case "done": {
              if (textId) {
                controller.enqueue({
                  type: "text-end",
                  id: textId,
                });

                textId = undefined;
              }

              if (reasoningId) {
                controller.enqueue({
                  type: "reasoning-end",
                  id: reasoningId,
                });

                reasoningId = undefined;
              }

              controller.enqueue({
                type: "finish",
                finishReason: "stop",
              });

              controller.close();

              break;
            }

            case "error": {
              controller.enqueue({
                type: "error",
                errorText: event.message,
              });

              controller.error(new Error(event.message));

              break;
            }
          }
        };

        try {
          await commands.sendMessage(
            {
              content: text,
              role: "user",
              parts: [],
              tokens: null,
            },
            channel,
          );
        } catch (error) {
          controller.error(
            error instanceof Error ? error : new Error(String(error)),
          );
        }
      },
    });
  }

  async reconnectToStream(): Promise<ReadableStream<UIMessageChunk> | null> {
    return null;
  }
}
