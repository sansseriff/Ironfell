# round-2, task2

Run: `.agents/bench/round-2/task2` (gitignored; screenshots below are downsized copies).

## Prompts

1. Build a parametric PCB-to-connector breakout study with shared parameters: `pitch` (0.8–2.0 mm), `boardThickness` (0.8–2.4 mm), and `pinCount` (4–12). Show three linked views simultaneously: (1) a 2D interactive top-down pad/via layout with draggable via offset handles, (2) a 3D view showing the PCB slab, plated through-hole cylinders, and connector housing extruded from the exact same parameters, and (3) a live 2D plot of minimum clearance vs. pitch across 0.8–2.0 mm with a vertical marker at the current pitch.
2. Add an inspection label on the 2D view pointing to the tightest via, increase `boardThickness` to 1.8 mm, and add a second stacked ground plane layer in the 3D view at mid-thickness.
3. Add a thermal-via ring around the connector mounting holes in both 2D and 3D without disturbing any existing manual overrides, labels, or slider positions.

Model `claude-opus-5-5`, effort `high`, both arms through `claude -p` with a resumed session; only tools and system prompt differ (plans/specs/code-model-experiment.md §4).

## Totals

| Metric | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|
| Turns completed | 3/3 | 3/3 |
| Wall clock | 866 s | 385 s (B/A 0.44×) |
| Model calls | 64 | 35 (B/A 0.55×) |
| Tool calls (errors) | 60 (0) | 32 (0) (B/A 0.53×) |
| Input tokens, uncached (incl. cache writes) | 117.3k | 90.4k (B/A 0.77×) |
| Input tokens, cache reads | 1.55M | 1.34M (B/A 0.87×) |
| Output tokens (of which thinking) | 78.9k (33.7k) | 43.9k (18.0k) (B/A 0.56×) |
| All tokens | 1.75M | 1.48M (B/A 0.85×) |
| Cost (USD, CLI's estimate) | $2.48 | $1.60 (B/A 0.65×) |
| Lines of code the agent wrote (all writes/edits/scripts) | 971 | 478 (B/A 0.49×) |
| Lines in the final artifact (A: index.html; B: code model sources) | 898 | 546 |

## Per turn

| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | A | 450 | 16 | 15 (0) | 62.1k | 167.1k | 52.4k | 1.40 | 763 | Write×1 screenshot×3 Edit×11 |
| 1 | B | 220 | 20 | 19 (0) | 49.0k | 372.2k | 25.2k | 0.83 | 252 | iron_index×1 iron_library×6 iron_run×7 iron_capture×5 |
| 2 | A | 102 | 18 | 17 (0) | 17.7k | 336.5k | 11.2k | 0.38 | 101 | Read×1 Edit×14 screenshot×2 |
| 2 | B | 96 | 9 | 8 (0) | 24.1k | 534.0k | 10.9k | 0.45 | 141 | iron_human_delta×1 iron_run×5 iron_capture×2 |
| 3 | A | 314 | 30 | 28 (0) | 37.5k | 1.05M | 15.4k | 0.70 | 107 | Read×4 Edit×21 screenshot×3 |
| 3 | B | 70 | 6 | 5 (0) | 17.4k | 436.5k | 7.7k | 0.33 | 85 | iron_human_delta×1 iron_run×2 iron_capture×2 |

## Human checks

| Step | Check | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|---|
| t2h1 | 3D view present | ✅ a canvas | – |
| t2h1 | pitch drives 2D | ✅ page changed | ✅ 2D scene changed |
| t2h1 | pitch drives 3D | ✅ canvas changed | ✅ 3D scene changed |
| t2h1 | pitch drives the plot | ➖ see human-pitch.png | ✅ model data changed (plot marker: see screenshot) |
| t2h1 | 2D via handle drags | ✅ handle at (247, 296) · frames p50 16.7 / p95 16.7 ms (page rAF) | ✅ via0_handle · frames p50 16.66 / p95 27.76 ms (engine frames (tick p50 3.18 ms)) |
| t2h1 | 3D follows the 2D drag | ✅ canvas changed | ✅ 3D scene changed |
| t2h1 | Cmd+Z reverts 2D and 3D together | ✅ handle back in place; 3D changed back; text changed | ✅ 2D back, 3D back |
| t2h3 | manual override kept | ❌ the dragged handle is back at its default after reload | ✅ overrides now [{"via0":{"dx":0,"dy":-0.7846153846153846}},{},{"cursor":{"d":"","dot":"","text":"","tx":0,"ty":0},"grid":"M -290 -186 L -290 372 M -145 -186 L -1 |
| t2h3 | slider positions kept | ✅ pitch 1.03 (was 1.03) | ✅ sliders [["slider",10],["pitch",1.03],["boardThickness",1.8],["pinCount",8]] (were [["slider",10],["pitch",1.03],["boardThickness",1.6],["pinCount",8]]; boardTh |
| | **passed** | 7/8 | 8/8 |

## Screenshots

- Turn 1: [A](../shots/task2/a-turn-1.jpg) · [B](../shots/task2/b-turn-1.jpg)
- Turn 2: [A](../shots/task2/a-turn-2.jpg) · [B](../shots/task2/b-turn-2.jpg)
- Turn 3: [A](../shots/task2/a-turn-3.jpg) · [B](../shots/task2/b-turn-3.jpg)

## Final replies

- **A turn 1**: I've built `index.html` as a single page. One set of parameters (pitch, board thickness, pin count, plus each via's offset) drives all three views, so they update together as you move a slider or drag a via. It loads with no console errors. I checked how it looks at the defaults (1.27 mm pitch, 1.6 mm board, 8 pins) and at one extreme (0.9 mm pitch, 2.4 mm board, 12 pins, all vias on one side, ghosted housing and section cut on). Dragging, hover linking and undo were not exercised, because the screenshot tool only loads the page. **Pad sizes are my own formulas, not from a standard or datashee
- **A turn 2**: I added the tightest-via label to the 2D view, set the board thickness to 1.8 mm, and added a ground plane in the 3D view at mid-thickness. The page loads with no console errors. - **Inspection label:** it points at the via with the least spacing to any copper on another pin, and names it, gives the spacing, says what it's close to, and shows the via's offset. It updates live as you drag vias or change the sliders, and turns red if that spacing drops below the 0.15 mm limit. At the screenshot's settings it points to via 1 at 0.635 mm from pad 2. Several vias tie for that value, and the label g
- **A turn 3**: There were no mounting holes before, so I added one at each end of the connector, each with a ring of 8 thermal vias, in both the 2D and 3D views. Your sliders (pitch 1.03, thickness 1.80, 8 pins), via offsets and the "tightest via V1" label are unchanged. The page loads with no console errors. **One visible side effect:** the board grew from 11.2 mm to 17.5 mm wide to make room for the holes. The 2D view therefore zooms out a little, and the 3D camera keeps its angle. **How the holes and rings are sized** (formulas I chose, not from a datasheet — they follow pitch and thickness): - **Mounting
- **B turn 1**: The study is built on `main`. The three shared sliders (`pitch` 0.8–2.0 mm, `boardThickness` 0.8–2.4 mm, `pinCount` 4–12) drive one geometry model, and all three views read from it. I tested a via drag through the overrides: it pushed clearance below the rule and the pad and via turned red. I then put the vias back to their default positions. **How the copper is sized.** These are my assumptions, and they're easy to change: - Pin diameter is 0.35 × pitch. - The plated-hole drill is the pin diameter + 0.20 mm, but never smaller than thickness ÷ 8 (an 8:1 plating aspect limit). - Plated-hole pad
- **B turn 2**: I added the inspection label, set the board to 1.8 mm and added the ground plane in the 3D view. I kept your changes: pitch at 1.03 mm and via 1 dragged closer to the pad row. **Inspection label (2D view).** The model now works out each via's closest gap to copper on any other pin and labels the via with the smallest one. - Right now that's **via 1**, 0.652 mm from pin 2's pad. The label also shows its pad Ø 0.425 mm and drill 0.225 mm. - The via gets a ring and a line to the label box. Both are purple while the gap meets the rule and turn red, with "✕ below rule" added, if it drops under 0.15
- **B turn 3**: The study had no connector mounting holes yet, so I added one at each end of the connector, each ringed by thermal vias, in both the 2D and 3D views. I only edited the models that draw the study. I compared the slider values and via drags before and after: they're unchanged (pitch 1.03 mm, boardThickness 1.8 mm, pinCount 8, and via 1 still dragged to dy −0.785 mm). **Geometry.** These sizes are my own choices, so tell me if your connector's datasheet differs: - Each hole is a 1.0 mm plated hole with a 1.6 mm pad, tied to ground. - The hole centre sits 1.6 mm beyond each end of the connector ho

## Human-step screenshots

- A: [human-durability](../shots/task2/a-human-durability.jpg) · [human-pitch](../shots/task2/a-human-pitch.jpg) · [human-via](../shots/task2/a-human-via.jpg)
- B: [human-durability](../shots/task2/b-human-durability.jpg) · [human-pitch](../shots/task2/b-human-pitch.jpg) · [human-via](../shots/task2/b-human-via.jpg)
