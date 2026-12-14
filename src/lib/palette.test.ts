import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const css = readFileSync(
  new URL("../assets/main.css", import.meta.url),
  "utf8",
);
function rgb(hex: string) {
  return [0, 2, 4].map((i) => Number.parseInt(hex.slice(i, i + 2), 16) / 255);
}
function luminance(rgb: number[]) {
  return rgb
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
}
it("keeps normal text readable on every canvas, rail and raised surface", () => {
  const palettes = [
    ...css.matchAll(/\{([^{}]*--surface-canvas:\s*#[^{}]+)\}/g),
  ];
  expect(palettes).toHaveLength(10);
  for (const [, block] of palettes) {
    const colors = Object.fromEntries(
      [...block.matchAll(/--surface-(\w+):\s*#(\w+)/g)].map(([, name, hex]) => [
        name,
        rgb(hex),
      ]),
    );
    for (const token of ["dimmed", "muted"]) {
      const weight =
        Number(
          css.match(
            new RegExp(
              `--ui-text-${token}:\\s*color-mix\\(\\s*in srgb,\\s*var\\(--surface-ink\\) (\\d+)%`,
            ),
          )?.[1],
        ) / 100;
      const text = luminance(
        colors.ink.map((c, i) => c * weight + colors.canvas[i] * (1 - weight)),
      );
      for (const bg of [colors.canvas, colors.sidebar, colors.raised]) {
        const surface = luminance(bg);
        expect(
          (Math.max(text, surface) + 0.05) / (Math.min(text, surface) + 0.05),
          `${token}: ${block}`,
        ).toBeGreaterThanOrEqual(4.5);
      }
    }
  }
});
