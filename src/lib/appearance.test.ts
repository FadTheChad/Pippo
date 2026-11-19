import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { describe, expect, it } from "vitest";
import { themes } from "../composables/useAppearance";

const html = readFileSync(new URL("../../index.html", import.meta.url), "utf8");
const startup = html.match(/<script>([\s\S]*?)<\/script>/)?.[1];

describe("appearance before Vue mounts", () => {
  for (const { value: theme } of themes) {
    for (const mode of ["light", "dark", "auto"]) {
      for (const systemDark of [false, true]) {
        it(`${theme}, ${mode}, system dark=${systemDark}`, () => {
          let dark = false;
          const root = {
            dataset: {} as Record<string, string>,
            classList: {
              toggle: (_: string, value: boolean) => {
                dark = value;
              },
            },
            // Any inline paint would mask CSS updates after startup.
            style: new Proxy(
              {},
              {
                set: () => {
                  throw new Error("Startup must not paint inline colors");
                },
              },
            ),
          };
          expect(startup).toBeTruthy();
          runInNewContext(startup ?? "", {
            document: { documentElement: root },
            localStorage: {
              getItem: (key: string) => (key === "pippo-theme" ? theme : mode),
            },
            matchMedia: () => ({ matches: systemDark }),
          });
          expect(root.dataset.theme).toBe(theme);
          expect(dark).toBe(mode === "dark" || (mode === "auto" && systemDark));
        });
      }
    }
  }

  it("still restores system mode when storage is unavailable", () => {
    let dark = false;
    expect(() =>
      runInNewContext(startup ?? "", {
        document: {
          documentElement: {
            dataset: {},
            classList: {
              toggle: (_: string, value: boolean) => {
                dark = value;
              },
            },
          },
        },
        localStorage: {
          getItem: () => {
            throw new Error("Storage blocked");
          },
        },
        matchMedia: () => ({ matches: true }),
      }),
    ).not.toThrow();
    expect(dark).toBe(true);
  });
});
