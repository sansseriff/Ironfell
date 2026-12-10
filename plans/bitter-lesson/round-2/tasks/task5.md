# round-2, task5

Run: `.agents/bench/round-2/task5` (gitignored; screenshots below are downsized copies).

## Prompts

1. Build a reusable RC low-pass filter stage component: inputs R (kΩ) and C (nF); it computes its own ABCD (two-port) matrix and its unloaded frequency response from 10 Hz to 1 MHz. Then build a reusable 'cascade' component made of three of these stages in series whose overall response is computed from its stages' computed ABCD outputs (so each stage's loading by the next is included), not recomputed from R and C directly. Show one cascade with sliders for R (1–100 kΩ) and C (0.1–100 nF) driving all three stages, a Bode magnitude plot (log frequency, dB) with each stage's own unloaded response and the cascade total, and a readout of the cascade's −3 dB frequency.
2. Place a second cascade beside the first, with its own R and C sliders. In the second cascade only, override stage 2's capacitor to 4.7 nF (its other stages still follow its sliders), and show a readout of the difference between the two cascades' −3 dB frequencies.
3. Add a tolerance study that reads the second cascade's stage outputs: 200 Monte Carlo samples with each R ±5% and each C ±10% (uniform), drawn as a translucent min–max envelope behind that cascade's nominal curve, plus a histogram of the sampled −3 dB frequencies. A 'Resample' button draws a fresh set of samples.

Model `claude-opus-5-5`, effort `high`, both arms through `claude -p` with a resumed session; only tools and system prompt differ (plans/specs/code-model-experiment.md §4).

## Totals

| Metric | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|
| Turns completed | 3/3 | 3/3 |
| Wall clock | 392 s | 474 s (B/A 1.21×) |
| Model calls | 24 | 55 (B/A 2.29×) |
| Tool calls (errors) | 21 (0) | 52 (1) (B/A 2.48×) |
| Input tokens, uncached (incl. cache writes) | 70.3k | 105.9k (B/A 1.51×) |
| Input tokens, cache reads | 426.8k | 2.75M (B/A 6.43×) |
| Output tokens (of which thinking) | 51.2k (7.0k) | 51.6k (18.9k) (B/A 1.01×) |
| All tokens | 548.4k | 2.90M (B/A 5.29×) |
| Cost (USD, CLI's estimate) | $1.47 | $2.12 (B/A 1.44×) |
| Lines of code the agent wrote (all writes/edits/scripts) | 1249 | 659 (B/A 0.53×) |
| Lines in the final artifact (A: index.html; B: code model sources) | 513 | 750 |

## Per turn

| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | A | 115 | 9 | 8 (0) | 19.1k | 61.3k | 14.5k | 0.40 | 366 | Write×1 screenshot×2 Edit×5 |
| 1 | B | 181 | 22 | 21 (0) | 48.8k | 681.9k | 21.0k | 0.81 | 332 | iron_index×1 iron_library×1 iron_run×16 iron_capture×3 |
| 2 | A | 110 | 9 | 8 (0) | 24.1k | 205.3k | 14.5k | 0.45 | 366 | Write×1 screenshot×4 Edit×3 |
| 2 | B | 106 | 10 | 9 (0) | 19.6k | 468.0k | 11.9k | 0.43 | 161 | iron_run×6 iron_capture×3 |
| 3 | A | 167 | 6 | 5 (0) | 27.2k | 160.3k | 22.3k | 0.61 | 517 | Write×1 screenshot×2 Edit×2 |
| 3 | B | 187 | 23 | 22 (1) | 37.4k | 1.60M | 18.8k | 0.88 | 166 | iron_run×12 iron_capture×10 |

## Human checks

| Step | Check | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|---|
| t5h1 | R slider | ✅ re-verified: 500 → 700 (the harness read <label>R</label><span>kΩ</span> as 'RkΩ'; now joins text nodes with spaces) | ✅ 10 → 30 |
| t5h2 | R slider | ✅ 500 → 700 | ✅ 10 → 30 |
| t5h2 | R slider changes the study | ✅ changed | ✅ changed |
| t5h2 | Cmd+Z undoes the R slider move | ✅ back to before | ✅ back to before |
| t5h3 | Resample changes the design | ✅ changed | ✅ changed |
| t5h3 | Cmd+Z undoes Resample | ❌ readouts differ from before | ❌ readouts differ from before |
| t5h1 | R slider changes the study | ✅ re-verified: changed | ✅ changed |
| t5h1 | Cmd+Z undoes the R slider move | ✅ re-verified: back to before | ✅ back to before |
| | **passed** | 7/8 | 7/8 |

## Screenshots

- Turn 1: [A](../shots/task5/a-turn-1.jpg) · [B](../shots/task5/b-turn-1.jpg)
- Turn 2: [A](../shots/task5/a-turn-2.jpg) · [B](../shots/task5/b-turn-2.jpg)
- Turn 3: [A](../shots/task5/a-turn-3.jpg) · [B](../shots/task5/b-turn-3.jpg)

## Final replies

- **A turn 1**: I've built the study in `index.html`. I checked it in screenshots at the default (R = 10 kΩ, C = 10 nF) and at the slider maximums (100 kΩ, 100 nF), with no console errors. I didn't drag the sliders or try undo/redo in the browser. **Results:** - **Default (10 kΩ, 10 nF):** the cascade's −3 dB frequency is **308.5 Hz**. A single stage's corner frequency, 1/(2πRC), is 1.592 kHz, so the cascade's −3 dB point is **0.194 × the single-stage corner**. That matches the known result for three identical loaded RC stages. - **Loading effect:** three identical stages that didn't load each other would rol
- **A turn 2**: There's now a second cascade beside the first, with its own R and C sliders. In it, stage 2's capacitor stays at 4.7 nF while stages 1 and 3 follow its sliders. A bar across the top shows the difference between the two cascades' −3 dB frequencies. I checked it in a screenshot at the default settings only. I haven't moved the sliders or tried undo/redo in a browser this turn. **At the default (both sliders at 10 kΩ / 10 nF):** - **Cascade A:** −3 dB at 308.5 Hz, same as before. - **Cascade B:** −3 dB at 374.5 Hz. - **Difference (B − A):** +66.05 Hz, or +21.41%, a ratio of 1.2141. Shrinking the 
- **A turn 3**: I added a 200-sample tolerance study to cascade B: an envelope behind its curve, a histogram of the sampled −3 dB frequencies, and a Resample button. I checked it in screenshots at the default slider settings only. I didn't drag sliders, press Resample, or time how fast it recomputes while dragging. **How it works:** the study reads cascade B's three stages as they currently are, including the 4.7 nF override on stage 2. For each sample it scales every R by a uniform ±5% factor and every C by a uniform ±10% factor. Each sample then goes through the same stage and cascade components as before, 
- **B turn 1**: I've built the RC filter stage and the three-stage cascade on the main page. At R = 10 kΩ and C = 10 nF the cascade's −3 dB frequency is **309 Hz**, against 1.592 kHz for one stage on its own (1/(2πRC)). That's 0.194 times the single-stage figure, which matches the textbook result for three identical loaded RC sections. As a check I set R to 47 kΩ: each stage's model picked up the new value, the cascade figure moved to 65.8 Hz, and the ratio stayed at 0.194. I then put R back to 10 kΩ, so you'll find two extra steps ("test R=47", "restore R=10") in your undo history. **How it's put together** 
- **B turn 2**: I've added cascade B beside cascade A, each with its own R and C sliders. With both pairs of sliders at 10 kΩ / 10 nF, B's −3 dB point is **375.4 Hz** against A's **309.2 Hz**. The new readout at the top right shows the difference: **+66.2 Hz** (B − A), which is **21.4 %** of A. **What changed** - **Layout:** to fit two cascades side by side, I rebuilt the page as two columns. Each column has its own sliders, a −3 dB readout, a schematic and a Bode plot. The old R/C sliders and the explanatory note were removed in the rebuild. The new sliders start at the same 10 kΩ and 10 nF. - **Stage 2 over
- **B turn 3**: I've added the tolerance study for cascade B. At 10 kΩ / 10 nF with C₂ at 4.7 nF, its 200 samples put the −3 dB frequency between **342 and 420 Hz**. That's a 78 Hz spread with a standard deviation of 17.3 Hz, around a mean of 375 Hz, the same as the nominal value. - **Tolerance model:** a new model, "Cascade B tolerance", takes B's three stage outputs. For each sample it takes each stage's two-port matrix and scales R by a uniform ±5 % and C by a uniform ±10 %. Every part gets its own random factor. It then multiplies the three stages through in series, so loading is still included. It works 

## Human-step screenshots

- A: [human-r-slider](../shots/task5/a-human-r-slider.jpg) · [human-resample](../shots/task5/a-human-resample.jpg)
- B: [human-r-slider](../shots/task5/b-human-r-slider.jpg) · [human-resample](../shots/task5/b-human-resample.jpg)
