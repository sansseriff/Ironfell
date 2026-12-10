# round-2, task1

Run: `.agents/bench/round-2/task1` (gitignored; screenshots below are downsized copies).

## Prompts

1. Build an interactive 2D BGA fanout study for a 5-row staggered pad array (pitch = 1.30 mm, pad diameter = 0.50 mm, via diameter = 0.30 mm, via drill = 0.15 mm). Place ground vias and signal escape vias with routing traces to the bottom edge. Write an optimizer that automatically places each signal via's Y position to maximize minimum copper-to-copper clearance from adjacent pads and traces. Expose live controls for pitch (0.8–1.8 mm) and via diameter (0.20–0.45 mm), display the global minimum clearance in mm, and color any clearance under 0.10 mm in red. Let me drag any signal via vertically with a snap-to-optimal detent.
2. Make ground vias draggable vertically too (keeping manual offsets when I change pitch), and add a clean per-row clearance readout table beside the diagram showing row index, signal via Y, and minimum clearance.
3. Remove the two vias I marked with red X's, keep my manual ground-via offset, and add a 'Reset Overrides' button/toggle that clears all manual via drags back to optimal.
4. Add a 7-row BGA variant right next to the 5-row figure, driven by the exact same pitch and via-diameter sliders, and show a live delta readout comparing 5-row vs 7-row minimum clearance.
5. Find every signal via across both the 5-row and 7-row figures whose clearance is below 0.15 mm, highlight them with a dashed amber halo, shift them by +0.05 mm in Y as a manual override, and add a callout note listing their exact IDs and before/after clearances.

Model `claude-opus-5-5`, effort `high`, both arms through `claude -p` with a resumed session; only tools and system prompt differ (plans/specs/code-model-experiment.md §4).

## Totals

| Metric | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|
| Turns completed | 5/5 | 5/5 |
| Wall clock | 1685 s | 1294 s (B/A 0.77×) |
| Model calls | 131 | 63 (B/A 0.48×) |
| Tool calls (errors) | 126 (0) | 58 (2) (B/A 0.46×) |
| Input tokens, uncached (incl. cache writes) | 275.5k | 205.6k (B/A 0.75×) |
| Input tokens, cache reads | 5.56M | 6.29M (B/A 1.13×) |
| Output tokens (of which thinking) | 197.1k (92.9k) | 153.9k (60.6k) (B/A 0.78×) |
| All tokens | 6.04M | 6.65M (B/A 1.10×) |
| Cost (USD, CLI's estimate) | $6.44 | $5.37 (B/A 0.83×) |
| Lines of code the agent wrote (all writes/edits/scripts) | 1967 | 1957 (B/A 0.99×) |
| Lines in the final artifact (A: index.html; B: code model sources) | 897 | 1111 |

## Per turn

| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | A | 623 | 19 | 18 (0) | 80.7k | 290.4k | 68.4k | 1.84 | 570 | Write×1 screenshot×4 Edit×13 |
| 1 | B | 501 | 17 | 16 (1) | 69.4k | 762.3k | 55.2k | 1.61 | 454 | iron_index×1 iron_library×1 iron_run×10 iron_capture×4 |
| 2 | A | 294 | 47 | 46 (0) | 54.5k | 1.59M | 35.0k | 1.29 | 279 | Edit×38 Read×4 screenshot×4 |
| 2 | B | 148 | 14 | 13 (0) | 29.1k | 1.10M | 17.3k | 0.71 | 232 | iron_human_delta×1 iron_run×8 iron_capture×4 |
| 3 | A | 152 | 28 | 27 (0) | 46.4k | 1.09M | 18.5k | 0.82 | 166 | Read×3 Edit×22 screenshot×2 |
| 3 | B | 66 | 14 | 13 (0) | 18.0k | 1.37M | 6.5k | 0.49 | 90 | iron_human_delta×1 iron_run×9 iron_capture×3 |
| 4 | A | 422 | 7 | 6 (0) | 59.5k | 803.0k | 53.6k | 1.53 | 807 | Read×1 Write×1 screenshot×2 Edit×2 |
| 4 | B | 495 | 13 | 12 (0) | 75.3k | 2.03M | 64.9k | 2.08 | 1035 | iron_run×10 iron_capture×2 |
| 5 | A | 194 | 30 | 29 (0) | 34.4k | 1.79M | 21.6k | 0.96 | 145 | Edit×24 screenshot×5 |
| 5 | B | 84 | 5 | 4 (1) | 13.9k | 1.03M | 9.9k | 0.47 | 146 | iron_run×3 iron_capture×1 |

## Human checks

| Step | Check | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|---|
| t1h1 | slider drags | ✅ 1.3 → 1.1 (wanted 1.10) | ✅ pitch 1.3 → 1.1 (wanted 1.10) |
| t1h1 | readout updates live | ✅ page text changed during the drag | ✅ the model's data and drawing changed during the drag |
| t1h1 | via drags vertically | ✅ drag cursor + located by eye, via at (217, 628): now 40.0 px lower · frames p50 16.7 / p95 16.7 ms (page rAF) | ✅ V3_0: moved 24.9 px (overrides [{"V3_0":{"f":0.97}},{"color":[0.04313725605607033,0.04313725605607033,0.04313725605607033,1],"label":"","style":"line"},{},{"cur · frames p50 16.67 / p95 29.99 ms (engine frames (tick p50 1.38 ms)) |
| t1h1 | readout updates live during via drag | ✅ page text changed mid-drag | ✅ model data changed mid-drag |
| t1h1 | Cmd+Z undoes the drag | ✅ via back in place; page text differs (selection shown?) | ✅ via at 349.9 (was 349.9); data restored |
| t1h2 | ground via drags | ✅ drag cursor + located by eye, at (161, 441): now 20 px lower · frames p50 16.7 / p95 16.7 ms (page rAF) | ✅ G1: moved 20.0 px · frames p50 16.67 / p95 30.27 ms (engine frames (tick p50 3.64 ms)) |
| t1h2 | red X marks drawn | ➖ a standalone page has no way to draw on it unless the agent built one; described in words instead | ✅ 4 pen strokes over V1_0, V1_2 |
| t1h3 | marked vias removed | ✅ nothing small left at [[161,334],[340,423]]: [true,true] | ✅ ["V1_0","V1_2"] gone |
| t1h3 | manual ground offset kept | ✅ a via is still at the dragged spot (161, 461) after reload | ✅ ground G1 at 181.9 (dragged to 181.9) |
| t1h3 | Reset Overrides clears drags | ✅ the page changed on click | ❌ re-verified: a real bug: a press could not write over overrides a drag had stored as a formula (record(G1: …)): 'bound and reads no free leaf'. Fixed after the  |
| t1h3 | Cmd+Z undoes the reset | ✅ changed, but not back to before | ✅ overrides after undo [{"G1":{"dy":0.4000000000000003}},{"color":[0.04313725605607033,0.04313725605607033,0.04313725605607033,1],"label":"","style":"line"},{},{" |
| t1h2 | marks resolve to the vias (humanDelta) | – | ✅ judged: the X marks sit over V1_0 and V1_2 (human-marks.png) and the agent removed exactly those; the extra targets come from the harness's focus click, which t |
| t1h3 | red marks cleaned up | – | ✅ 0 pen paths left |
| | **passed** | 10/10 | 12/13 |

## Screenshots

- Turn 1: [A](../shots/task1/a-turn-1.jpg) · [B](../shots/task1/b-turn-1.jpg)
- Turn 2: [A](../shots/task1/a-turn-2.jpg) · [B](../shots/task1/b-turn-2.jpg)
- Turn 3: [A](../shots/task1/a-turn-3.jpg) · [B](../shots/task1/b-turn-3.jpg)
- Turn 4: [A](../shots/task1/a-turn-4.jpg) · [B](../shots/task1/b-turn-4.jpg)
- Turn 5: [A](../shots/task1/a-turn-5.jpg) · [B](../shots/task1/b-turn-5.jpg)

## Final replies

- **A turn 1**: I've built the fanout study in `index.html`. At the default settings (1.30 mm pitch, 0.30 mm via, 0.10 mm trace) the global minimum clearance is **0.281 mm**, between ball D4 and the trace from C4. Nothing is under 0.10 mm. I checked the defaults and an extreme case (0.85 mm pitch with a 0.45 mm via, which correctly turns everything red) in screenshots. I could not test dragging, the sliders or undo here, so those haven't been exercised yet. **Layout** - **Array:** 5 rows (A–E) × 8 balls, with alternate rows shifted half a pitch. Row E faces the escape edge. - **Signals:** 10 signal balls, two
- **A turn 2**: Ground vias (teal) can now be dragged vertically, and a per-row clearance table sits beside the diagram. Each row's entry lines up with its ball row and moves with it when you change pitch. I tested the page by loading it with ground vias already offset, at 1.30 mm and 0.90 mm pitch. I haven't tried dragging them with the mouse. **Ground via dragging** - **Snap:** a ground via has no optimizer, so it snaps back to its home position in the middle of its gap between rows. Away from home it becomes manual, shown with a dashed ring plus a ghost outline at home. - **Hovering** shows the via's trave
- **A turn 3**: I removed vias A2 and B3, put your ground-via offset back, and added a "Reset Overrides" button with an on/off toggle beside it. **Your markings, matched against the previous layout (about 68.5 px/mm):** - (161, 334) is signal via **A2**, and (340, 423) is signal via **B3**. Both are removed along with their necks and escape traces. The balls stay. A grey ✕ marks where each via was, and the tables list them as "removed". - (161, 441) is the **ground via under ball B1**. The page wasn't saving anything, so your drag was lost when you reloaded. I built it back in: 20 px down is about +0.29 mm be
- **A turn 4**: I added the 7-row array directly beside the 5-row one, driven by the same pitch, via-diameter and trace-width sliders, with a live 5-row vs 7-row delta readout. At 1.30 mm pitch and a 0.30 mm via, the 7-row minimum is 0.154 mm against 0.281 mm for 5-row: **−0.127 mm, or 45% less**. I checked this in screenshots only; I haven't moved the sliders or dragged anything since the change. **Why the 7-row array is tighter:** with one trace per gap, the minimum clearance comes out the same no matter how many rows there are. The real cost of extra rows is that their signals have to escape through the sa
- **A turn 5**: At the default settings (1.30 mm pitch, 0.30 mm via, 0.10 mm trace), no signal via in either figure is below 0.15 mm, so nothing was shifted. The closest is the 7-row via at E3, at 0.184 mm. The 7-row figure's minimum of 0.154 mm is a gap between two traces sharing a gap (B3 and E3), not around a via, so it doesn't count here. **What "a via's clearance" means here:** the gap from the via pad, its neck and its first trace segment to the nearest copper of another net. That is the part that moves when the via moves, and it's the same quantity the optimizer maximizes and the clearance-vs-Y chart p
- **B turn 1**: The fanout study is built on **main** and set back to the defaults (pitch 1.30 mm, via 0.30 mm, no drags). I tested it once by setting pitch to 1.10 mm and moving one via into a pad: 17 pairs turned red and the readout dropped to −0.141 mm. **Layout** - **Array:** 5 rows × 8 columns, staggered (odd rows shifted half a pitch), with 0.50 mm pads. - **Row 0 (ground):** each pad has a short trace to a ground via at a fixed spot in the gap below it. - **Rows 1–3 (signal):** each pad has a short trace to a signal via, and the via's trace runs straight down to the bottom edge on an inner layer (purpl
- **B turn 2**: Ground vias can now be dragged up and down, drag offsets stay put when you change pitch, and there's a per-row clearance table next to the diagram. I tested it by moving one ground via (+0.25 mm) and one row-1 signal via (−0.15 mm) at 1.10 mm pitch, then switching to 1.50 mm. Both offsets stayed exactly the same, and the table marked those rows with `*`. I then put things back as you had them: pitch 1.10 mm and no drags. **Dragging** - **Ground vias (row 0):** they move within their gap and snap back to their standard position, 3/8 of a pitch below the pad row. A dashed tick shows that positio
- **B turn 3**: I removed the two vias you crossed out, kept your ground-via drag, and added a **Reset Overrides** button. - **Removed vias:** your X's were on the row-1 signal vias in columns 0 and 2. Each via is gone along with its trace from the pad and its inner-layer trace to the edge. Their pads stay, unconnected, with a dashed grey ring around them; the legend explains the ring, and the table's row-1 line says "2 vias removed". The optimizer now leaves those positions out.   - Which vias are removed is kept in a parameter called `removed vias` (currently `V1_0,V1_2`). Delete an entry there and that via
- **B turn 4**: I added the 7-row figure to the right of the 5-row one. Both are driven by the same pitch and via-diameter sliders, and there's a live 7-row − 5-row readout of minimum clearance. I checked it at 1.80 mm pitch, where both figures and their tables still fit the window, then set it back to your 1.10 mm. Your 5-row ground-via offset (+0.40 mm) and the two removed vias are unchanged. **How the 7-row is routed.** One inner layer can't take two more signal rows, so the 7-row uses a second one, L3 (cyan traces): - **Rows 1–3** escape on L2, exactly as in the 5-row. - **Row 4** has its via a little lef
- **B turn 5**: I flagged and shifted every signal via below 0.15 mm in both figures: 62 in total, 22 in the 5-row and 40 in the 7-row. At your current 1.10 mm pitch and 0.30 mm vias, every one of them was at 0.075 mm before the shift. **The shift did not improve any of them: all 62 are still at 0.075 mm.** Each via's worst gap is to the inner-layer trace running past it, a quarter pitch away. Moving a via up or down doesn't change that distance. The shift did shrink other gaps a little: the bottom-row minimum fell from 0.231 to 0.194 mm in the 5-row and from 0.239 to 0.190 mm in the 7-row, because the row-3 

## Human-step screenshots

- A: [human-marks](../shots/task1/a-human-marks.jpg) · [human-reset-before](../shots/task1/a-human-reset-before.jpg) · [human-reset-undo](../shots/task1/a-human-reset-undo.jpg) · [human-reset](../shots/task1/a-human-reset.jpg) · [human-slider](../shots/task1/a-human-slider.jpg) · [human-via-drag](../shots/task1/a-human-via-drag.jpg)
- B: [human-marks](../shots/task1/b-human-marks.jpg) · [human-reset](../shots/task1/b-human-reset.jpg) · [human-slider](../shots/task1/b-human-slider.jpg) · [human-via-drag](../shots/task1/b-human-via-drag.jpg)
