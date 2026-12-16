/**
 * Visual-quality benchmark cases (mission M4 / evidence B): Iron vs a named web
 * stack on matched briefs, judged blind on design quality, before and after a
 * screenshot-informed refinement turn, in light/dark and wide/narrow.
 *
 * Opt-in like the rest of `creative/`: not in `../tasks.ts` (`TASKS`) or
 * `../run-round.sh`. The steps are exported through `CREATIVE_TASKS`
 * (`./tasks.ts`) so `../../benchmark-code-model.ts --task vq-…` drives them with
 * the same agent CLI, model, effort and turn budget for both arms.
 *
 * Fairness: both arms receive the identical prompt text. The web-stack line is
 * addressed to "a web page" build and is recorded per case (`webStack`); the
 * judges never see it (`judgeBrief` omits it), so the stack cannot unblind a
 * side. The refinement prompt adds no content, so judges cannot tell a
 * pre-refinement pair from a post-refinement one by its requests.
 *
 * Each case's steps:
 *   1. prompt  build (brief + design contract + stack line)
 *   2. human   `<id>-before`  capture light/dark × wide/narrow, measure, and append
 *                             the measured problems to the next prompt
 *   3. prompt  refinement (`VQ_REVISION_PROMPT`, identical for both arms)
 *   4. human   `<id>-after`   capture the same matrix again
 *   5. human   `<id>-use`     functional check: drag a handle live, Cmd+Z (`./human.ts`)
 */
import type { Step } from "../tasks";

export type WebStack = "html" | "react" | "three";
export type Dimension = "2d" | "3d";
export type VqStage = "before" | "after";
export type VqScheme = "light" | "dark";
export type VqWidth = "wide" | "narrow";

export const VQ_STAGES: readonly VqStage[] = ["before", "after"];
export const VQ_VARIANTS = [
  "wide-light",
  "wide-dark",
  "narrow-light",
  "narrow-dark",
] as const;
export type VqVariant = (typeof VQ_VARIANTS)[number];

/** Window sizes for captures (CSS px). Wide matches the arms' 1600×1000 window. */
export const VQ_SIZES: Record<VqWidth, { w: number; h: number }> = {
  wide: { w: 1600, h: 1000 },
  narrow: { w: 900, h: 1000 },
};

/** File name of one capture inside an arm directory, e.g. `vq-after-narrow-dark.png`. */
export const vqShotName = (stage: VqStage, variant: VqVariant) => `vq-${stage}-${variant}.png`;

/** The stack instruction, addressed only to a web-page build. */
export const STACK_LINES: Record<WebStack, string> = {
  html:
    "Toolkit, if you are building a web page: plain HTML, CSS and SVG or Canvas with vanilla JavaScript; no frameworks or libraries. (Ignore this line if you are not building a web page.)",
  react:
    "Toolkit, if you are building a web page: React 18 loaded as ES modules from https://esm.sh/react@18.3.1 and https://esm.sh/react-dom@18.3.1/client, with htm from https://esm.sh/htm@3.1.1 instead of JSX; no other UI or chart library. (Ignore this line if you are not building a web page.)",
  three:
    "Toolkit, if you are building a web page: Three.js from https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js (addons from the same version's examples/jsm) for the 3D view, and plain HTML, CSS and SVG for everything else. (Ignore this line if you are not building a web page.)",
};

/** Design contract shared by every brief: the axes the judges score, asked of both arms. */
export const DESIGN_CONTRACT =
  "Design requirements, as important as the content: it should look like a carefully designed product, not a default demo. " +
  "Fit a 1600×1000 window with nothing overlapping or clipped, and when the window is 900 px wide reflow the layout (stack or wrap panels) so nothing is cut off or squeezed unreadable. " +
  "Follow the system light/dark appearance, with both themes deliberately designed and legible. " +
  "Define colours once as named tokens (background, surface, text, muted text, accent, warning, and one per data series) and use only those, in both themes. " +
  "Mark every value the person can drag (handles, draggable numbers, slider thumbs) with a consistent visual cue that fits your palette, stays legible in both themes and responds to hover or drag.";

/** The refinement turn: identical for both arms, no new content. */
export const VQ_REVISION_PROMPT =
  "Refinement pass: do not add features or change what the study shows. " +
  "Look at your current result with your screenshot or capture tool and review it as a demanding visual designer would: hierarchy, alignment and spacing, typography, colour choices and token consistency, contrast in light and dark appearance, how easily people can identify draggable values, and how the layout holds at 1600 and 900 px wide. " +
  "Fix the most important problems you find, check the result again, and end with a short list of what you changed.";

export interface VqCase {
  readonly id: string;
  readonly title: string;
  readonly webStack: WebStack;
  readonly dimension: Dimension;
  readonly optIn: true;
  /** The content brief, without the stack line: what both arms build and what judges read. */
  readonly brief: string;
  /** Regex source for the handle the functional step drags (falls back to any draggable). */
  readonly handle: string;
}

export const VQ_CASES: readonly VqCase[] = [
  {
    id: "vq-html-filter",
    title: "Active low-pass filter designer",
    webStack: "html",
    dimension: "2d",
    optIn: true,
    handle: "cutoff|corner|f_?c|freq|marker|handle",
    brief:
      "Build an active low-pass filter designer for a unity-gain Sallen–Key stage. " +
      "Show a Bode magnitude and phase plot (10 Hz–100 kHz, log axis) with the −3 dB point marked; a cutoff marker I can drag directly on the magnitude plot (100 Hz–20 kHz, default 1 kHz) and a Q value I can drag as a scrubbable number (0.5–2.0, default 0.707); " +
      "a schematic of the stage with computed resistor values rounded to E24 (both capacitors 10 nF); readouts for cutoff frequency, Q, peaking (dB) and group delay at 100 Hz; and a small step-response plot.",
  },
  {
    id: "vq-react-battery",
    title: "Home solar and battery day planner",
    webStack: "react",
    dimension: "2d",
    optIn: true,
    handle: "peak|solar|sun|capacity|battery|handle",
    brief:
      "Build a home solar and battery day planner. " +
      "Show a 24-hour stacked area chart of solar generation, household load and battery charge/discharge, with grid import and export drawn below the axis and battery state of charge as a line on a secondary axis; " +
      "a peak-solar handle I can drag on the chart (2–8 kW, default 5) and a battery capacity I can drag as a scrubbable number (5–20 kWh, default 10); " +
      "summary cards for self-consumption (%), grid import (kWh), export (kWh) and net cost at 0.30 per kWh imported and 0.08 per kWh exported; and a compact legend.",
  },
  {
    id: "vq-three-beam",
    title: "Cantilever beam load explorer",
    webStack: "three",
    dimension: "3d",
    optIn: true,
    handle: "load|arrow|force|position|handle",
    brief:
      "Build a cantilever beam load explorer. " +
      "Show a 3D view of a 2 m steel I-beam fixed to a wall at its left end, bending under a point load, with deflection exaggerated by a stated scale factor and bending stress coloured along the beam with a legend; well-framed by default and orbitable. " +
      "Let me drag the load arrow along the beam (0.2–2.0 m, default 1.5) and drag the load magnitude as a scrubbable number (0.5–10 kN, default 4). " +
      "Beside the 3D view, show shear-force and bending-moment diagrams aligned to the beam's length, and readouts for tip deflection (mm), maximum bending stress (MPa) and safety factor against 250 MPa yield (warning colour below 1.5).",
  },
  {
    id: "vq-three-heatsink",
    title: "Pin-fin heatsink thermal explorer",
    webStack: "three",
    dimension: "3d",
    optIn: true,
    handle: "cut|plane|slice|section|handle",
    brief:
      "Build a pin-fin heatsink thermal explorer. " +
      "Show a 3D heatsink (60×60 mm base with a square grid of pins) coloured by temperature with a legend, airflow arrows, and a cut plane showing the temperature inside, with a handle in the 3D view to drag the cut plane through the part; well-framed by default and orbitable. " +
      "Let me drag the fan airflow (0.5–5 m/s, default 2) and the pins per side (4–12, default 8) as scrubbable numbers. " +
      "Add a plot of thermal resistance against airflow with the current point marked and a 0.8 K/W target line, and readouts for base temperature with 40 W into 25 °C air, thermal resistance (K/W) and pressure drop (Pa).",
  },
] as const;

/** Prompt text both arms receive for the build turn. */
export const vqBuildPrompt = (c: VqCase) => `${c.brief}\n\n${DESIGN_CONTRACT}\n\n${STACK_LINES[c.webStack]}`;

/** The judge-visible request text: brief and design contract, never the stack line. */
export const vqJudgeBrief = (c: VqCase) => `${c.brief} ${DESIGN_CONTRACT}`;

export const vqSteps = (c: VqCase): Step[] => [
  { kind: "prompt", text: vqBuildPrompt(c) },
  { kind: "human", id: `${c.id}-before` },
  { kind: "prompt", text: VQ_REVISION_PROMPT },
  { kind: "human", id: `${c.id}-after` },
  { kind: "human", id: `${c.id}-use` },
];

export const VQ_TASKS: Record<string, Step[]> = Object.fromEntries(VQ_CASES.map((c) => [c.id, vqSteps(c)]));

export const getVqCase = (id: string) => VQ_CASES.find((c) => c.id === id);

/** Parse a vq human-step id into its case and phase, or null. */
export function parseVqStep(id: string): { c: VqCase; phase: "before" | "after" | "use" } | null {
  const m = /^(vq-[a-z0-9-]+)-(before|after|use)$/.exec(id);
  const c = m ? getVqCase(m[1]) : undefined;
  return c && m ? { c, phase: m[2] as "before" | "after" | "use" } : null;
}
