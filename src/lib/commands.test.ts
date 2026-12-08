import { describe, expect, it } from "vitest";
import { type CommandContext, matchCommands, parseSlash } from "./commands";

const saved = { isDraft: false, pinned: false, canRegenerate: true };
const draft = { isDraft: true, pinned: false, canRegenerate: false };
function ids(input: string, ctx: CommandContext) {
  const query = parseSlash(input);
  return query === null ? [] : matchCommands(query, ctx).map((cmd) => cmd.id);
}

describe("slash commands", () => {
  it("lists all available commands in order for a bare slash", () => {
    expect(ids("/", saved)).toEqual([
      "connect",
      "model",
      "new",
      "rename",
      "pin",
      "export",
      "regenerate",
      "import",
      "theme",
      "settings",
    ]);
    expect(ids("/", draft)).toEqual([
      "connect",
      "model",
      "new",
      "import",
      "theme",
      "settings",
    ]);
  });
  it("matches id prefixes before label word prefixes", () => {
    expect(ids("/re", saved)).toEqual(["rename", "regenerate"]);
    expect(ids("/s", saved)).toEqual(["settings", "model"]);
    expect(ids("/PDF", saved)).toEqual(["import"]);
    expect(ids("/foo", saved)).toEqual([]);
  });
  it.each(["/connect x", "a /b", "//", " /", "/a\nb"])(
    "does not parse %j as a command",
    (input) => {
      expect(parseSlash(input)).toBeNull();
    },
  );
  it("changes the pin label without changing the trigger", () => {
    const pinned = { ...saved, pinned: true };
    expect(matchCommands("pin", saved)[0]?.label).toBe("Pin chat");
    expect(matchCommands("pin", pinned)[0]?.label).toBe("Unpin chat");
    expect(ids("/unpin", pinned)).toEqual(["pin"]);
  });
});
