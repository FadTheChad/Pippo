export type CommandId =
  | "connect"
  | "model"
  | "new"
  | "rename"
  | "pin"
  | "export"
  | "regenerate"
  | "import"
  | "theme"
  | "settings";

export type CommandContext = {
  isDraft: boolean;
  pinned: boolean;
  canRegenerate: boolean;
};

export type SlashCommand = {
  id: CommandId;
  label: string;
  description: string;
  icon: string;
  when?: (ctx: CommandContext) => boolean;
};

const savedChat = (ctx: CommandContext) => !ctx.isDraft;

export const COMMANDS: readonly SlashCommand[] = [
  {
    id: "connect",
    label: "Connect a provider",
    description: "Set up an AI service",
    icon: "i-lucide-plug",
  },
  {
    id: "model",
    label: "Switch model",
    description: "Browse available models",
    icon: "i-lucide-cpu",
  },
  {
    id: "new",
    label: "New chat",
    description: "Open a draft tab",
    icon: "i-lucide-square-pen",
  },
  {
    id: "rename",
    label: "Rename chat",
    description: "Edit the title",
    icon: "i-lucide-pencil",
    when: savedChat,
  },
  {
    id: "pin",
    label: "Pin chat",
    description: "Change sidebar placement",
    icon: "i-lucide-pin",
    when: savedChat,
  },
  {
    id: "export",
    label: "Export chat",
    description: "Save as Markdown",
    icon: "i-lucide-download",
    when: savedChat,
  },
  {
    id: "regenerate",
    label: "Regenerate response",
    description: "Retry the last reply",
    icon: "i-lucide-refresh-cw",
    when: (ctx) => ctx.canRegenerate,
  },
  {
    id: "import",
    label: "Import PDFs",
    description: "Add books to the library",
    icon: "i-lucide-file-up",
  },
  {
    id: "theme",
    label: "Change theme",
    description: "Choose a palette",
    icon: "i-lucide-palette",
  },
  {
    id: "settings",
    label: "Open settings",
    description: "Adjust preferences",
    icon: "i-lucide-settings",
  },
];

export function parseSlash(input: string): string | null {
  return /^\/([^\s/]*)$/.exec(input)?.[1]?.toLowerCase() ?? null;
}

export function matchCommands(
  query: string,
  ctx: CommandContext,
): SlashCommand[] {
  const byId: SlashCommand[] = [];
  const byLabel: SlashCommand[] = [];
  for (const cmd of COMMANDS) {
    if (cmd.when && !cmd.when(ctx)) continue;
    const item =
      cmd.id === "pin" && ctx.pinned ? { ...cmd, label: "Unpin chat" } : cmd;
    if (item.id.startsWith(query)) byId.push(item);
    else if (
      item.label
        .toLowerCase()
        .split(" ")
        .some((word) => word.startsWith(query))
    )
      byLabel.push(item);
  }
  return byId.concat(byLabel);
}
