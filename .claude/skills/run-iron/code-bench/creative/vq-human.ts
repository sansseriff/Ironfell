/**
 * Human steps for the visual-quality cases (`./vq-cases.ts`), dispatched from
 * `creativeHumanStep` (`./human.ts`) for ids `vq-<case>-{before,after,use}`.
 *
 * `before` / `after` capture the light/dark × wide/narrow matrix on the arm's own
 * page (Playwright colour-scheme emulation, which Iron follows while its
 * appearance setting is "system"; viewport or `PageHost.ironStudy` for width),
 * measure it with `vq-metrics.py`, and record functional checks. `before` also
 * appends the measured problems to the arm's next prompt (the refinement turn),
 * so the revision is informed by the same model-free measurements on both arms.
 * `use` reuses `handleGestureCheck` for a live drag and Cmd+Z.
 */
import { spawnSync } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { Check } from "../human";
import type { PageHost } from "../page-host";
import { handleGestureCheck, type CheckFn, type CreativeArm, type CreativeMemory, type PageDriver } from "./human";
import {
  VQ_SIZES,
  VQ_VARIANTS,
  parseVqStep,
  vqShotName,
  type VqScheme,
  type VqStage,
  type VqWidth,
} from "./vq-cases";

const METRICS_PY = join(dirname(fileURLToPath(import.meta.url)), "vq-metrics.py");

/** What a capture step needs from a page; live runs adapt `PageHost`, offline checks mock it. */
export interface CaptureDriver {
  shot(path: string): Promise<unknown>;
  /** null restores the default (no emulation). */
  setScheme(s: VqScheme | null): Promise<void>;
  setWidth(w: VqWidth): Promise<void>;
  /** Document scroll vs client width (web arm); null where not measurable (Iron). */
  overflow(): Promise<{ scrollWidth: number; clientWidth: number } | null>;
}

export function captureDriverFor(arm: CreativeArm, h: PageDriver): CaptureDriver | null {
  if (typeof (h as unknown as CaptureDriver).setScheme === "function") return h as unknown as CaptureDriver;
  const host = h as Partial<PageHost>;
  const page = host.page;
  if (!page) return null;
  return {
    shot: (p) => host.shot!(p),
    async setScheme(s) {
      await page.emulateMedia({ colorScheme: s });
      // The web page reloads as a person opening it in that appearance would; Iron follows live.
      if (arm === "a") await page.reload();
      await page.waitForTimeout(arm === "a" ? 1200 : 800);
    },
    async setWidth(wd) {
      const { w, h: hh } = VQ_SIZES[wd];
      if (arm === "a") await page.setViewportSize({ width: w, height: hh });
      else await host.ironStudy!(w, hh);
      await page.waitForTimeout(700);
    },
    async overflow() {
      if (arm === "b") return null;
      return page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      }));
    },
  };
}

export type VqMetrics = {
  stage: VqStage;
  missing: string[];
  variants: Record<string, { size: number[]; lum_mean: number; lum_std: number }>;
  theme_delta?: number;
  dark_minus_light_lum?: number;
  narrow_vs_crop_delta?: number;
  narrow_right_edge?: number;
  narrow_bottom_edge?: number;
  narrow_width_ok?: boolean;
  narrow_overflow?: { scrollWidth: number; clientWidth: number } | null;
};

export function measure(armDir: string, stage: VqStage): VqMetrics {
  const r = spawnSync("python3", [METRICS_PY, "metrics", armDir, stage], { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`vq-metrics.py failed: ${(r.stderr ?? "").trim()}`);
  return JSON.parse(r.stdout) as VqMetrics;
}

/** Heuristic thresholds (documented in README): functional signals, not quality. */
export const THRESHOLDS = { themeDelta: 6, darkerBy: 15, reflowDelta: 4, edgeContact: 0.35 };

export function metricChecks(m: VqMetrics, check: CheckFn) {
  check("captures complete", m.missing.length === 0, m.missing.length ? `missing ${m.missing.join(", ")}` : "4 of 4 views");
  if (m.missing.length) return;
  const follows = m.theme_delta! > THRESHOLDS.themeDelta && m.dark_minus_light_lum! < -THRESHOLDS.darkerBy;
  check(
    "follows system dark appearance",
    follows,
    `light/dark mean pixel delta ${m.theme_delta}, luminance change ${m.dark_minus_light_lum}`,
  );
  check(
    "narrow window reflows",
    m.narrow_width_ok === true && m.narrow_vs_crop_delta! > THRESHOLDS.reflowDelta,
    m.narrow_width_ok === false
      ? "narrow capture is not narrower than wide"
      : `900 px view differs from a crop of the 1600 px view by ${m.narrow_vs_crop_delta}`,
  );
  check(
    "narrow window not clipped at edges",
    m.narrow_right_edge! < THRESHOLDS.edgeContact,
    `content touches right edge on ${(m.narrow_right_edge! * 100).toFixed(0)}% of rows (bottom ${(m.narrow_bottom_edge! * 100).toFixed(0)}%)`,
  );
  const o = m.narrow_overflow;
  check(
    "no horizontal scroll at 900 px",
    o ? o.scrollWidth <= o.clientWidth + 1 : null,
    o ? `scrollWidth ${o.scrollWidth} vs clientWidth ${o.clientWidth}` : "not measurable on this arm",
  );
}

/** The measured problems, phrased for the agent's next (refinement) prompt. */
export function metricNotes(checks: Check[]): string {
  const bad = checks.filter((c) => c.pass === false);
  const head =
    "Measurements the person's harness took of your current result in four views (light and dark system appearance, 1600 and 900 px wide windows):";
  return bad.length
    ? `${head}\n${bad.map((c) => `- ${c.name}: no (${c.detail})`).join("\n")}`
    : `${head} no measured problems.`;
}

async function captureMatrix(stage: VqStage, cap: CaptureDriver, dir: string, check: CheckFn) {
  let overflow: VqMetrics["narrow_overflow"] = null;
  for (const scheme of ["light", "dark"] as const) {
    try {
      await cap.setScheme(scheme);
    } catch (e) {
      check(`set ${scheme} appearance`, false, String(e instanceof Error ? e.message : e));
      continue;
    }
    for (const width of ["wide", "narrow"] as const) {
      try {
        await cap.setWidth(width);
        if (width === "narrow" && scheme === "light") overflow = await cap.overflow();
        await cap.shot(join(dir, vqShotName(stage, `${width}-${scheme}`)));
      } catch (e) {
        check(`capture ${width}-${scheme}`, false, String(e instanceof Error ? e.message : e));
      }
    }
  }
  // Leave the page as the next step expects it: wide, default appearance.
  await cap.setWidth("wide").catch(() => {});
  await cap.setScheme(null).catch(() => {});
  return overflow;
}

export async function visualQualityStep(
  id: string,
  arm: CreativeArm,
  h: PageDriver,
  dir: string,
  mem: CreativeMemory,
  check: CheckFn,
  out: Check[],
) {
  const p = parseVqStep(id);
  if (!p) {
    check("known creative human step", false, `unregistered creative human step id "${id}"`);
    return;
  }
  if (p.phase === "use") {
    await handleGestureCheck(id, new RegExp(p.c.handle, "i"), [40, -24], 0, false, arm, h, dir, mem, check);
    return;
  }
  const cap = captureDriverFor(arm, h);
  if (!cap) {
    check("capture driver", false, "page cannot switch appearance or width");
    return;
  }
  const overflow = await captureMatrix(p.phase, cap, dir, check);
  const m = measure(dir, p.phase);
  m.narrow_overflow = overflow;
  writeFileSync(join(dir, `vq-${p.phase}-metrics.json`), JSON.stringify(m, null, 1));
  const first = out.length;
  metricChecks(m, check);
  if (p.phase === "before") mem.notes.push(metricNotes(out.slice(first)));
}

export const vqCapturesPresent = (dir: string, stage: VqStage) =>
  VQ_VARIANTS.every((v) => existsSync(join(dir, vqShotName(stage, v))));
