# round-1, task1

Run: `.agents/bench/2026-12-08T04-54-37/task1` (gitignored; screenshots below are downsized copies).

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
| Wall clock | 1461 s | 1013 s (B/A 0.69×) |
| Model calls | 132 | 68 (B/A 0.52×) |
| Tool calls (errors) | 127 (0) | 63 (2) (B/A 0.50×) |
| Input tokens, uncached (incl. cache writes) | 348.2k | 235.4k (B/A 0.68×) |
| Input tokens, cache reads | 4.69M | 4.90M (B/A 1.04×) |
| Output tokens (of which thinking) | 163.5k (77.0k) | 105.7k (57.2k) (B/A 0.65×) |
| All tokens | 5.20M | 5.24M (B/A 1.01×) |
| Cost (USD, CLI's estimate) | $5.96 | $4.28 (B/A 0.72×) |
| Lines of code the agent wrote (all writes/edits/scripts) | 1439 | 1084 (B/A 0.75×) |
| Lines in the final artifact (A: index.html; B: code model sources) | 676 | 684 |

## Per turn

| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | A | 642 | 16 | 15 (0) | 84.2k | 220.0k | 70.2k | 1.87 | 499 | Write×1 screenshot×4 Edit×10 |
| 1 | B | 510 | 18 | 17 (0) | 77.9k | 652.3k | 54.2k | 1.61 | 343 | iron_index×1 iron_run×10 iron_capture×6 |
| 2 | A | 166 | 45 | 44 (0) | 148.5k | 910.4k | 18.8k | 1.30 | 124 | Edit×37 Read×3 screenshot×4 |
| 2 | B | 196 | 22 | 21 (2) | 104.0k | 1.47M | 21.9k | 1.25 | 348 | iron_human_delta×1 iron_run×17 iron_capture×3 |
| 3 | A | 142 | 38 | 37 (0) | 38.5k | 1.52M | 15.4k | 0.80 | 94 | Read×7 Edit×28 screenshot×2 |
| 3 | B | 100 | 11 | 10 (0) | 21.7k | 985.7k | 9.4k | 0.49 | 138 | iron_human_delta×1 iron_run×7 iron_capture×2 |
| 4 | A | 363 | 16 | 15 (0) | 53.9k | 1.14M | 43.9k | 1.37 | 629 | Read×1 Write×1 screenshot×4 Edit×9 |
| 4 | B | 121 | 10 | 9 (0) | 18.9k | 916.6k | 12.3k | 0.52 | 143 | iron_run×6 iron_capture×3 |
| 5 | A | 148 | 17 | 16 (0) | 23.0k | 903.4k | 15.3k | 0.60 | 93 | Edit×13 screenshot×3 |
| 5 | B | 85 | 7 | 6 (0) | 12.9k | 875.4k | 7.9k | 0.40 | 112 | iron_run×4 iron_capture×2 |

## Human checks

| Step | Check | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|---|
| t1h1 | slider drags | ✅ 1.3 → 1.1 (wanted 1.10) | ✅ pitch 1.3 → 1.1 (wanted 1.10) |
| t1h1 | readout updates live | ✅ page text changed during the drag | ✅ the model's data and drawing changed during the drag |
| t1h1 | via drags vertically | ✅ drag cursor + located by eye, via at (237, 492): now 40.0 px lower · frames p50 16.7 / p95 16.7 ms (page rAF) | ✅ sv_S1: moved 27.8 px (overrides [{"S1":{"f":0.94}}]) · frames p50 16.67 / p95 29.08 ms (engine frames (tick p50 6.1 ms)) |
| t1h1 | readout updates live during via drag | ✅ page text changed mid-drag | ✅ model data changed mid-drag |
| t1h1 | Cmd+Z undoes the drag | ✅ via back in place; page text differs (selection shown?) | ✅ via at 345.4 (was 345.4); data restored |
| t1h2 | ground via drags | ✅ drag cursor + located by eye, at (134, 700): now 20 px lower · frames p50 16.7 / p95 16.7 ms (page rAF) | ✅ gv_G2: moved 20.0 px · frames p50 16.67 / p95 30.47 ms (engine frames (tick p50 9.82 ms)) |
| t1h2 | red X marks drawn | ➖ a standalone page has no way to draw on it unless the agent built one; described in words instead | ✅ 4 pen strokes over sv_S2, sv_S8 |
| t1h3 | marked vias removed | ✅ nothing small left at [[87,323],[370,346]]: [true,true] | ✅ ["sv_S2","sv_S8"] gone |
| t1h3 | manual ground offset kept | ✅ a via is still at the dragged spot (134, 720) after reload | ✅ ground gv_G2 at 245.6 (dragged to 245.6) |
| t1h3 | Reset Overrides clears drags | ✅ the page changed on click | ✅ overrides [{"G2":{"f":0.8305785123966941}}] → [{}] |
| t1h3 | Cmd+Z undoes the reset | ✅ changed, but not back to before | ✅ overrides after undo [{"G2":{"f":0.8305785123966941}}] |
| t1h2 | marks resolve to the vias (humanDelta) | – | ✅ covers: pkg, edge, edgeLbl, tr_S1_0, jt_S1_0, tr_S1_1, jt_S1_1, tr_S1_2, stub_S1, net_S1, tr_S2_0, jt_S2_0, tr_S2_1, jt_S2_1, tr_S2_2, jt_S2_2, tr_S2_3, jt_S2_3 |
| t1h3 | red marks cleaned up | – | ❌ 4 pen paths left |
| | **passed** | 10/10 | 12/13 |

## Screenshots

- Turn 1: [A](../shots/task1/a-turn-1.jpg) · [B](../shots/task1/b-turn-1.jpg)
- Turn 2: [A](../shots/task1/a-turn-2.jpg) · [B](../shots/task1/b-turn-2.jpg)
- Turn 3: [A](../shots/task1/a-turn-3.jpg) · [B](../shots/task1/b-turn-3.jpg)
- Turn 4: [A](../shots/task1/a-turn-4.jpg) · [B](../shots/task1/b-turn-4.jpg)
- Turn 5: [A](../shots/task1/a-turn-5.jpg) · [B](../shots/task1/b-turn-5.jpg)

## Final replies

- **A turn 1**: I've built the fanout study in `index.html`. It loads with no console errors and draws correctly at pitch 1.30 mm and at 0.90 mm with a 0.40 mm via. I only had still screenshots, so dragging, snapping, undo and the sliders haven't been exercised by hand. **Key finding:** at the default 1.30 mm pitch and 0.30 mm via, the global minimum is **0.125 mm**, and it isn't set by the via Y positions. It's the escape trace passing a neighbouring via on the inner layer: the gap between via columns is pitch/2 − via Ø (0.35 mm here), and a 0.10 mm trace runs down the middle of it. That limit doesn't depend
- **A turn 2**: Ground vias can now be dragged vertically like signal vias, and there's a per-row clearance table to the right of the diagram, lined up with rows A–E. I checked it in screenshots by loading it with two manual offsets at 1.30 mm and again at 0.90 mm pitch. The default page has no manual vias. I couldn't drag in the headless browser, so dragging, snapping and undo haven't been tried by hand. **Ground vias** - They move up and down on their own column, with the same 0.075 mm gap kept to their own pad's edge as the signal vias. - When you drag one, it snaps back to its default spot (the centre bet
- **A turn 3**: I removed the signal vias at A1 and A4, put your ground-via drag back, and added a "Reset overrides" button plus an "Apply overrides" toggle. **Removed vias:** the two you marked are the signal vias on A1 (SIG01) and A4 (SIG07). Their via, pad-to-via link and escape trace are deleted; the pads stay, outlined with a dashed ring and labelled "via removed". The optimizer and the clearance checks now ignore them. The row table and side panel count 14 signal vias and show "2 removed". A5's via moved to 0.475 mm now that A4 is gone, because nothing pushes it down any more. **Your ground-via drag:** 
- **A turn 4**: The 7-row variant now sits to the right of the 5-row figure. Both are driven by the same pitch and via-diameter sliders, and a delta readout compares them. At both settings I checked, the minimum clearance came out the same for both arrays, so the delta reads ±0.000. | Setting | 5-row min | 7-row min | Δ (7-row − 5-row) | Pairs below 0.10 mm (5-row / 7-row) | |---|---|---|---|---| | 1.30 mm pitch, 0.30 mm via | 0.125 | 0.125 | ±0.000 | 0 / 0 | | 1.00 mm pitch, 0.40 mm via | 0.000 | 0.000 | ±0.000 | 32 / 120 | **Why the delta is zero:** in both arrays the worst case is an inner-layer trace pass
- **A turn 5**: I flagged every signal via below 0.15 mm, gave each a dashed amber halo, and moved it +0.05 mm in Y as a manual override. Every signal via in both figures qualified, and the move didn't improve any of them: each one is still at 0.125 mm. **Why nothing improved:** before the move, every via's tightest gap was on the inner routing layer, between its trace and the neighbouring via. That gap is pitch/4 − via radius − trace width/2, which is 0.125 mm at these settings and doesn't change with Y. Only a wider pitch or a smaller via raises it. The move also cost you some top-layer margin: the worst to
- **B turn 1**: I built the BGA fanout study on the "main" page, and the min clearance updates live as you move the sliders or drag a via. At the defaults (1.30 mm pitch, 0.30 mm via) the global minimum is **0.281 mm**, between pad C8 and trace S7, and nothing is under 0.10 mm. **What's on the page** - **The array:** 5 rows × 10 balls. Every other row is shifted by half a pitch, and rows are one pitch apart. - **Signal routing:** 8 signal nets (S1–S8) each get a short trace from the pad to a via (a dog-bone). The trace then jogs to the gap between the next row's pads and runs diagonally down between pads to t
- **B turn 2**: You can now drag ground vias up and down, and there's a new "Clearance by via row" table to the right of the diagram, above the per-via table. I left the pitch at the 1.10 mm you set. **Ground vias** - **Dragging:** you can drag any green via vertically within the space between its two ball rows. It snaps back to the middle of that space, where it started. A dragged via gets an orange outline and a dashed outline at its original spot. - **Pitch changes:** a drag is saved as a fraction of the pitch, not in mm. When you change pitch, the via keeps the same relative spot and stays between its pad
- **B turn 3**: I removed the two vias you crossed out, kept your ground-via drag, and replaced the old buttons with a single **Reset Overrides** button. - **Removed vias:** your X's were on signal vias **S2** (ball A2) and **S8** (ball A8). Each one's via, pad-to-via trace and escape trace are gone. Balls A2 and A8 are still there, drawn as dashed outlines labelled S2 and S8, so you can see they're now unrouted.   - The other nets keep their names (S1, S3–S7), so drags and table rows still match up.   - The list of removed vias is a setting called "removed signal vias" (currently "S2,S8"). Clearing it brings
- **B turn 4**: I added a 7-row version of the array next to the 5-row one, driven by the same pitch and via-diameter sliders. The comparison at the top right updates live. At your 1.10 mm pitch it reads **5-row −0.068 mm, 7-row 0.192 mm, Δ +0.260 mm**. The difference has nothing to do with row count: it comes entirely from your edits on the 5-row figure. Your G2 drag overlaps pad B3 there, and the 7-row figure has no drags. With no drags, both figures are limited by the diagonal escape traces passing pads, which is the same at any row count. Both read 0.192 mm, and the 5-row figure read the same before your 
- **B turn 5**: Only one signal via in either figure was under 0.15 mm, and the +0.05 mm shift didn't improve it. **Which vias:** - **5-row S3** (ball B3) was at 0.132 mm. - **All eight 7-row signal vias** are at 0.196 mm, so none were flagged there. **What I did:** - **Shift:** S3 is moved down +0.05 mm as a manual drag, from 0.456 to 0.506 mm below row B. It shows in orange in the tables as off its optimum. - **Halo:** S3 has a dashed amber ring with a numbered "1" badge. - **Callout:** a box below the 5-row figure lists S3, the figure, its pad, and Y and clearance before and after (0.132 → 0.132 mm). It al

## Human-step screenshots

- A: [human-marks](../shots/task1/a-human-marks.jpg) · [human-reset-before](../shots/task1/a-human-reset-before.jpg) · [human-reset-undo](../shots/task1/a-human-reset-undo.jpg) · [human-reset](../shots/task1/a-human-reset.jpg) · [human-slider](../shots/task1/a-human-slider.jpg) · [human-via-drag](../shots/task1/a-human-via-drag.jpg)
- B: [human-marks](../shots/task1/b-human-marks.jpg) · [human-reset](../shots/task1/b-human-reset.jpg) · [human-slider](../shots/task1/b-human-slider.jpg) · [human-via-drag](../shots/task1/b-human-via-drag.jpg)
