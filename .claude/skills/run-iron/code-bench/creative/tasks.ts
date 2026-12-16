/**
 * Opt-in visual competition and novel-interaction invention benchmark cases
 * for the `run-iron` code-bench harness.
 *
 * Strictly opt-in: these cases live under `code-bench/creative/` and are NOT
 * registered in `../tasks.ts` (`TASKS`) or run by default in `../run-round.sh`.
 * They reuse `Step` from `../tasks.ts` verbatim so every case plugs directly
 * into the existing benchmark harness types.
 *
 * Tracks:
 *  - `visual-competition`: pushes editorial polish, typographic hierarchy,
 *    colour semantics, dense multi-panel information design, and 2D+3D finish
 *    head-to-head while still requiring live interaction and undo.
 *  - `novel-interaction`: explicitly asks the agent to invent bespoke direct-
 *    manipulation interactions beyond stock sliders, then tests whether the
 *    invented gestures actually work smoothly, stay discoverable, and integrate
 *    with undo and multi-turn refinement.
 */
import type { Step } from "../tasks";
import { VQ_TASKS } from "./vq-cases";

export type CreativeTrack = "visual-competition" | "novel-interaction";

export interface CreativeCase {
  /** Unique case ID (disjoint from core `TASKS` in `../tasks.ts`). */
  readonly id: string;
  readonly track: CreativeTrack;
  readonly title: string;
  /** Explicitly opt-in: never included in default red-team rounds automatically. */
  readonly optIn: true;
  /** What bitter-lesson thesis or toolkit boundary this case puts under stress. */
  readonly hypothesis: string;
  /** Interleaved prompt and human steps using the exact `code-bench/tasks.ts` `Step` type. */
  readonly steps: readonly Step[];
  /** 1-indexed prompt turns selected for blind visual judging. */
  readonly judgeTurns: readonly number[];
  /** Human step IDs whose before/after screenshots should be attached to blind pairs. */
  readonly judgeInteractionSteps: readonly string[];
  /** Primary rubric axes emphasised when interpreting blind scores for this case. */
  readonly rubricFocus: readonly string[];
}

export const CREATIVE_CASES: readonly CreativeCase[] = [
  // ---- Track 1: Visual Competition -----------------------------------------
  {
    id: "vis-orbital-atlas",
    track: "visual-competition",
    title: "Earth–Mars Transfer & Launch Window Atlas",
    optIn: true,
    hypothesis:
      "Tests whether Iron's post-Phase-A layout, typography, open plots, and clean 3D framing can compete head-to-head with raw HTML on publication-grade visual craft without losing live direct manipulation or Cmd+Z undo.",
    judgeTurns: [1, 2],
    judgeInteractionSteps: ["vis1h1"],
    rubricFocus: [
      "visual_craft",
      "legibility",
      "colour_semantics",
      "explanatory_value",
      "finish",
      "three_d",
    ],
    steps: [
      {
        kind: "prompt",
        text:
          "Design a publication-grade interactive Earth–Mars transfer & launch-window atlas (aim for the visual restraint and typographic clarity of a Distill.pub / NASA flight-dynamics poster, fitting cleanly inside 1600×1000 with zero overlapping labels or clipped readouts). " +
          "Include three tightly aligned panels: " +
          "(1) a 2D heliocentric ecliptic diagram showing Sun, Earth orbit (1.000 AU), Mars orbit (1.524 AU, eccentricity 0.0934), the active Lambert/Hohmann transfer ellipse, Earth-at-departure and Mars-at-arrival markers, phase-angle arc, and tangential Δv₁/Δv₂ vector annotations — let me drag Mars's departure phase handle along its orbit directly on the diagram; " +
          "(2) a launch-window trade plot of total Δv (km/s) vs time-of-flight (150–350 days) showing the departure Δv₁, arrival Δv₂, and total Δv curves, a horizontal 6.0 km/s mission-budget reference line, and a live vertical marker at the current time-of-flight; " +
          "(3) a compact mission budget header/sidebar with sliders for Time of Flight (150–350 days, default 259) and Departure Eccentric Anomaly / Launch Offset (0–360°, default 0) plus crisp typographic readouts for Δv₁, Δv₂, total Δv (highlighted in warning colour if > 6.0 km/s), C3 launch energy (km²/s²), and required departure phase angle.",
      },
      { kind: "human", id: "vis1h1" },
      {
        kind: "prompt",
        text:
          "Keep my current slider setting and any handle drag intact, and elevate the atlas with two additions while maintaining the clean editorial hierarchy: " +
          "(1) add a linked 3D heliocentric view showing the Sun, Earth's ecliptic orbit ring, Mars's inclined orbit ring (1.85° exaggerated cleanly by 4× with an explicit caption note so the inclination reads clearly), and the 3D transfer arc with departure/arrival markers staying live-synced as I drag; " +
          "(2) add a 'Fast Transit vs Hohmann' comparison toggle or preset button plus a translucent Δv penalty band on the trade plot comparing the current fast/custom trajectory against the minimum-energy Hohmann baseline, with a compact delta readout (ΔTOF in days, ΔΔv in km/s).",
      },
      { kind: "human", id: "vis1h2" },
    ],
  },
  {
    id: "vis-acoustic-chamber",
    track: "visual-competition",
    title: "Architectural Acoustics & Room-Mode Studio",
    optIn: true,
    hypothesis:
      "Tests dense scientific information design: continuous 2D standing-wave field rendering, readable overlays, multi-series acoustic response with fill-between treatment bands, and disciplined colour semantics.",
    judgeTurns: [1, 2],
    judgeInteractionSteps: ["vis2h1"],
    rubricFocus: [
      "visual_craft",
      "legibility",
      "colour_semantics",
      "explanatory_value",
      "finish",
    ],
    steps: [
      {
        kind: "prompt",
        text:
          "Design an editorial-quality architectural acoustics & room-mode studio for a rectangular listening room (default length L = 6.2 m, width W = 4.4 m, height H = 2.9 m) inside 1600×1000 with clean grid alignment, generous breathing room, and disciplined colour semantics (diverging signed pressure palette with a clear legend, never decorative clutter). " +
          "Show: " +
          "(1) a 2D top-down floor plan displaying the computed standing-wave pressure field p(x,y) at the active probe frequency (summing axial and tangential modes up to 250 Hz), room dimensions, a draggable listener position marker, and a draggable primary speaker marker; " +
          "(2) a log-frequency low-end modal response plot (25–250 Hz, dB) at the current listener position, annotated with the room's Schroeder frequency and vertical markers for the first three axial modes (1,0,0), (0,1,0), and (0,0,1); " +
          "(3) controls for Length (4.0–9.0 m), Width (3.0–7.0 m), and Probe Frequency (30–200 Hz, default 55 Hz), plus a clean readout card showing the Bolt-area ratio assessment, Schroeder frequency (Hz), and local SPL deviation at the listener seat.",
      },
      { kind: "human", id: "vis2h1" },
      {
        kind: "prompt",
        text:
          "Preserve my dragged listener/speaker positions and slider settings, then add an acoustic treatment comparison without crowding the layout: " +
          "(1) add a 'Bass Traps' absorption control (0–100%, default 45%) and a 'Reset Placement' button that snaps listener and speaker back to the 38% listening-position rule; " +
          "(2) overlay the treated room response beside the untreated curve on the frequency plot with a translucent fill-between attenuation band and a clear legend; " +
          "(3) add a structured compact table listing the top 6 strongest room modes (indices n,m,l, frequency in Hz, type axial/tangential, and peak reduction in dB).",
      },
      { kind: "human", id: "vis2h2" },
    ],
  },

  // ---- Track 2: Novel-Interaction Invention ---------------------------------
  {
    id: "ix-caustic-sculptor",
    track: "novel-interaction",
    title: "Direct-Manipulation Wavefront & Caustic Sculptor",
    optIn: true,
    hypothesis:
      "Tests novel-interaction invention where raw HTML normally excels: can an agent invent a genuinely expressive, discoverable direct-manipulation gesture beyond stock sliders and still keep 60 fps responsiveness, clear affordances, and Cmd+Z undo?",
    judgeTurns: [1, 2],
    judgeInteractionSteps: ["ix1h1", "ix1h2"],
    rubricFocus: [
      "interaction_invention",
      "interaction_clarity",
      "visual_craft",
      "explanatory_value",
      "finish",
    ],
    steps: [
      {
        kind: "prompt",
        text:
          "Build an interactive 2D optical caustic & freeform reflector sculptor: a collimated bundle of 45 parallel rays enters from the left, reflects off a smooth freeform mirror curve defined by 5 control stations (cubic spline or smooth polynomial), and strikes a vertical receiver screen on the right where caustic intensity accumulates. " +
          "Do NOT rely on a bank of generic sliders to shape the mirror — INVENT a clear, satisfying direct-manipulation interaction right on the optical canvas (for example: direct 2D control-vertex sculpting with visible curvature/normal hairpins, a draggable aimable beam-aperture gate, or a 'target focus magnet' on the receiver screen with live sensitivity feedback). " +
          "Make the invented interaction immediately discoverable via clean visual affordances and a 1-line gesture hint. " +
          "Include a live receiver intensity-profile plot (irradiance vs screen height Y), a compact readout of peak concentration ratio and caustic width (mm), a single Beam Spread slider (20–120 mm), and full Cmd+Z undo for direct canvas manipulations.",
      },
      { kind: "human", id: "ix1h1" },
      {
        kind: "prompt",
        text:
          "Keep my sculpted mirror shape from the previous step intact, and invent a SECOND complementary direct interaction on the canvas or plot (for example: a draggable focal-window bracket on the receiver screen that isolates and highlights only the mirror rays landing inside that bracket, or a movable caustic probe Loupe/slit that measures local ray convergence angle). " +
          "Also add an 'Auto-Focus to Target' button that optimizes the mirror stations to concentrate rays onto the target height (with before/after peak concentration readout, undoable via Cmd+Z), plus a 'Reset Mirror' button.",
      },
      { kind: "human", id: "ix1h2" },
    ],
  },
  {
    id: "ix-linkage-choreographer",
    track: "novel-interaction",
    title: "Spatial Four-Bar Linkage & Coupler Gesture Lab",
    optIn: true,
    hypothesis:
      "Tests spatial authoring & inverse-kinematic scrubbing: asks the agent to replace numeric link-length inputs with direct geometric manipulation, curve scrubbing, and waypoint synthesis while preserving undo and durability.",
    judgeTurns: [1, 2],
    judgeInteractionSteps: ["ix2h1", "ix2h2"],
    rubricFocus: [
      "interaction_invention",
      "interaction_clarity",
      "visual_craft",
      "explanatory_value",
      "finish",
    ],
    steps: [
      {
        kind: "prompt",
        text:
          "Build an interactive planar four-bar linkage & coupler-curve synthesis lab. " +
          "Instead of forcing the user to type link lengths into numeric sliders, INVENT a direct spatial manipulation workflow on the mechanism canvas: " +
          "let me drag the grounded pivots, link joints, and coupler tracing pen directly in 2D to reshape the mechanism live (updating the full 360° coupler curve instantaneously), AND invent a direct phase-scrubbing gesture (such as dragging the crank pin around its circle or scrubbing directly along the coupler curve to drive the mechanism). " +
          "Make every interactive handle visually distinct and self-explanatory (clear cursor/ring affordance, Grashof classification badge, live link lengths drawn cleanly beside links). " +
          "Beside the mechanism, show a transmission-angle plot over the full 0–360° crank cycle with a shaded <40° poor-transmission warning band and a live marker at the current crank angle, a Play/Pause drive control, and a Crank Speed slider. Ensure direct drags undo cleanly with Cmd+Z.",
      },
      { kind: "human", id: "ix2h1" },
      {
        kind: "prompt",
        text:
          "Preserve my reshaped linkage from the previous step, and add a direct-manipulation path-synthesis workflow: " +
          "place 3 draggable target waypoints on the canvas (clearly numbered W1, W2, W3) with live dashed residual lines from each waypoint to its nearest point on the current coupler curve and an RMS path-error readout (mm). " +
          "Add an 'Optimize to Waypoints' button that adjusts the linkage geometry to minimize RMS error across W1–W3 (showing before/after RMS error, undoable with Cmd+Z) and a 'Reset Linkage' button.",
      },
      { kind: "human", id: "ix2h2" },
    ],
  },
] as const;

/**
 * Drop-in `Record<string, Step[]>` map compatible with `TASKS` in `../tasks.ts`,
 * including the visual-quality cases so `benchmark-code-model.ts --task vq-…` runs them.
 * Opt-in only: consumers must import from `code-bench/creative/tasks.ts`.
 */
export const CREATIVE_TASKS: Record<string, Step[]> = {
  ...Object.fromEntries(CREATIVE_CASES.map((c) => [c.id, [...c.steps]])),
  // Visual-quality cases (`./vq-cases.ts`), judged by `./vq.ts`, not `./judge.ts`.
  ...VQ_TASKS,
};

export function getCreativeCase(id: string): CreativeCase | undefined {
  return CREATIVE_CASES.find((c) => c.id === id);
}

export function listCreativeCases(track?: CreativeTrack): readonly CreativeCase[] {
  return track ? CREATIVE_CASES.filter((c) => c.track === track) : CREATIVE_CASES;
}

export function promptsForCase(id: string): string[] {
  const c = getCreativeCase(id);
  if (!c) throw new Error(`Unknown creative benchmark case: ${id}`);
  return c.steps
    .filter((s): s is { kind: "prompt"; text: string } => s.kind === "prompt")
    .map((s) => s.text);
}
