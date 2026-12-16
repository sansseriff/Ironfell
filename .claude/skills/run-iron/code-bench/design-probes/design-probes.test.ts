/**
 * Free, offline checks for the design probes (no browser, no model, < 1 s):
 *
 *   cd .claude/skills/run-iron/code-bench/design-probes && bun test
 *
 * 1. The measurements the smoke relies on, on synthetic images with known answers.
 * 2. The API survey's integrity: every finding cites a line that says what it quotes.
 * 3. Live calls into the shipped normaliser that code-model scenes go through, so
 *    "code models cannot name a token" is observed, not asserted from memory.
 *    These print the current answer and assert only that the survey agrees with it.
 */
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { PngImage } from "../png";
import { contrast, hueName, inkBounds, modalColour, textColour, near, overflow, overlaps, toRgb, type RGB } from "./measure";
import { ROOT, builtInTokens, survey } from "./api-surface";
import { hexColour } from "../../../../../src-ui/model/scene";

const W = 200, H = 100;
const image = (bg: RGB): PngImage => {
  const data = new Uint8Array(W * H * 3);
  for (let i = 0; i < W * H; i++) data.set(bg, i * 3);
  return { w: W, h: H, bpp: 3, data };
};
const fill = (img: PngImage, x0: number, y0: number, w: number, h: number, c: RGB) => {
  for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) img.data.set(c, (y * W + x) * 3);
  return img;
};

describe("measure", () => {
  test("ink bounds find a box and ignore near-background noise", () => {
    const img = fill(fill(image([255, 255, 255]), 20, 30, 50, 10, [174, 116, 62]), 150, 5, 2, 2, [250, 250, 250]);
    expect(inkBounds(img, [255, 255, 255])).toEqual([20, 30, 70, 40]);
    expect(inkBounds(img, [255, 255, 255], [0, 0, 10, 10])).toBeNull();
  });
  test("overflow says which side a label escapes its layout box", () => {
    // A slider box at [20,30,70,40] with its label drawn 18 px above and readout 12 px right.
    expect(overflow([20, 30, 70, 40], [20, 12, 100, 40])).toEqual({ left: 0, top: 18, right: 30, bottom: 0, max: 30 });
    expect(overflow([0, 0, 10, 10], [1, 1, 9, 9]).max).toBe(0);
  });
  test("overlaps report pairs past a minimum area", () => {
    const found = overlaps([{ id: "a", box: [0, 0, 10, 10] }, { id: "b", box: [9, 0, 20, 10] }, { id: "c", box: [30, 0, 40, 10] }], 5);
    expect(found.map((o) => [o.a, o.b, o.area])).toEqual([["a", "b", 10]]);
  });
  test("modal colour is the fill, not its antialiased edge", () => {
    const img = fill(fill(image([252, 252, 251]), 10, 10, 60, 20, [42, 120, 214]), 70, 10, 1, 20, [150, 180, 230]);
    expect(near(modalColour(img, [0, 0, W, H], [252, 252, 251]), [42, 120, 214], 4)).toBe(true);
  });
  test("text colour is the covered core, not the antialiased edge that outnumbers it", () => {
    const bg: RGB = [18, 19, 20];
    // A thin label: 30 core pixels in ink, 80 edge pixels part way to the page.
    const img = fill(fill(image(bg), 10, 10, 30, 1, [240, 239, 236]), 10, 11, 40, 2, [70, 70, 70]);
    expect(modalColour(img, [0, 0, W, H], bg)).toEqual([70, 70, 70]);
    expect(textColour(img, [0, 0, W, H], bg)).toEqual([240, 239, 236]);
    // Text left in the light theme's ink on a dark page stands out from nothing.
    const stale = fill(image(bg), 10, 10, 30, 2, [11, 11, 11]);
    expect(contrast(textColour(stale, [0, 0, W, H], bg, 0.1, 4)!, bg)).toBeLessThan(1.5);
  });
  test("colour parsing covers Iron's resolved forms", () => {
    expect(toRgb("#ae743e")).toEqual([174, 116, 62]);
    expect(toRgb([0.5, 0, 1, 1])).toEqual([128, 0, 255]);
    expect(toRgb({ rgba: [1, 1, 1, 1] })).toEqual([255, 255, 255]);
    expect(toRgb("@accent")).toBeNull();
  });
  test("hue names and contrast are what a person would say", () => {
    expect(hueName([174, 116, 62])).toBe("orange");
    expect(hueName([42, 120, 214])).toBe("blue");
    expect(hueName([128, 128, 128])).toBe("grey");
    expect(contrast([0, 0, 0], [255, 255, 255])).toBeCloseTo(21, 5);
  });
});

describe("api survey", () => {
  const found = survey();
  test("covers the four concerns", () => {
    expect(new Set(found.map((f) => f.concern))).toEqual(new Set(["slider-colour", "theme-tokens", "flex-usage", "flex-sizing"]));
  });
  test("every cited line exists and says what the finding quotes", () => {
    for (const f of found) {
      expect(f.evidence.at.length).toBeGreaterThan(0);
      for (const e of f.evidence.at) {
        const line = readFileSync(join(ROOT, e.file), "utf8").split("\n")[e.line - 1] ?? "";
        expect(line.trim().startsWith(e.text.slice(0, 60)) || e.text === line.trim().slice(0, e.text.length) || line.includes(e.text)).toBe(true);
      }
    }
  });
  test("built-in tokens carry a light and a dark value", () => {
    const tokens = builtInTokens();
    expect(tokens.length).toBeGreaterThan(5);
    for (const t of tokens) expect(toRgb(t.light) && toRgb(t.dark)).toBeTruthy();
  });
});

describe("shipped behaviour the survey describes", () => {
  const found = survey();
  const verdict = (id: string) => found.find((f) => f.id === id)?.verdict;
  test("code-model scene colours and @tokens", () => {
    expect(hexColour("#2a78d6")).toBe("#2a78d6ff");
    // A model's scene names a token; its `_ui` input carries the theme's colours (code_model_worker.ts).
    let tokenAccepted: boolean;
    try { tokenAccepted = hexColour("@accent", "#00000000", new Map([["accent", "#2a78d6ff"]])) === "#2a78d6ff"; } catch { tokenAccepted = false; }
    console.log(`scene hexColour('@accent'): ${tokenAccepted ? "accepted" : "throws"}`);
    expect(verdict("code-model-token-colours")).toBe(tokenAccepted ? "ok" : "gap-api");
  });
});
