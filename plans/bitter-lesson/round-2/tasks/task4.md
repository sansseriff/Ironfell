# round-2, task4

Run: `.agents/bench/round-2/task4` (gitignored; screenshots below are downsized copies).

## Prompts

1. Build an interactive 2D Ising model: a 128×128 spin lattice with periodic boundaries evolving live by Metropolis Monte Carlo (one sweep per frame), with sliders for temperature T (1.0–4.0, in J/k_B) and external field h (−1 to 1), a play/pause control, and live plots of magnetization per spin and energy per spin over the last few hundred sweeps. Mark the Onsager critical temperature on the temperature slider.
2. Add a 'Quench' button that randomizes all spins and sets T to 1.5, and let me paint spins up by dragging across the lattice (hold Shift to paint spins down).
3. Add a temperature sweep: when I press 'Sweep', step T from 1.5 to 3.5 in 21 steps, equilibrating at each, and progressively fill plots of specific heat and magnetic susceptibility vs T, so the peak near the critical temperature shows up while I watch.

Model `claude-opus-5-5`, effort `high`, both arms through `claude -p` with a resumed session; only tools and system prompt differ (plans/specs/code-model-experiment.md §4).

## Totals

| Metric | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|
| Turns completed | 3/3 | 3/3 |
| Wall clock | 397 s | 295 s (B/A 0.74×) |
| Model calls | 59 | 37 (B/A 0.63×) |
| Tool calls (errors) | 56 (0) | 34 (0) (B/A 0.61×) |
| Input tokens, uncached (incl. cache writes) | 115.2k | 122.9k (B/A 1.07×) |
| Input tokens, cache reads | 809.0k | 1.36M (B/A 1.69×) |
| Output tokens (of which thinking) | 47.0k (12.6k) | 30.8k (12.9k) (B/A 0.66×) |
| All tokens | 971.2k | 1.52M (B/A 1.56×) |
| Cost (USD, CLI's estimate) | $1.68 | $1.51 (B/A 0.90×) |
| Lines of code the agent wrote (all writes/edits/scripts) | 917 | 377 (B/A 0.41×) |
| Lines in the final artifact (A: index.html; B: code model sources) | 803 | 772 |

## Per turn

| Turn | Arm | s | calls | tools (err) | fresh in | cached in | out | $ | lines | tools used |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | A | 111 | 6 | 5 (0) | 18.2k | 21.9k | 13.8k | 0.38 | 462 | Write×1 screenshot×2 Edit×2 |
| 1 | B | 124 | 20 | 19 (0) | 36.9k | 461.7k | 12.5k | 0.53 | 161 | iron_index×1 iron_library×6 iron_run×8 iron_capture×4 |
| 2 | A | 63 | 16 | 15 (0) | 13.2k | 123.4k | 7.5k | 0.24 | 107 | Edit×13 screenshot×2 |
| 2 | B | 28 | 7 | 6 (0) | 7.1k | 290.1k | 3.0k | 0.15 | 50 | iron_human_delta×1 iron_run×3 iron_capture×2 |
| 3 | A | 224 | 37 | 36 (0) | 83.7k | 663.7k | 25.7k | 1.07 | 348 | Read×2 Edit×29 screenshot×5 |
| 3 | B | 142 | 10 | 9 (0) | 78.9k | 612.3k | 15.4k | 0.82 | 166 | iron_run×7 iron_capture×2 |

## Human checks

| Step | Check | Arm A (HTML/SVG/JS) | Arm B (Iron code mode) |
|---|---|---|---|
| t4h1 | animation plays | ✅ the study changes over time | ✅ the study changes over time |
| t4h1 | pause holds it still | ✅ still after pause | ✅ still after pause |
| t4h1 | animates at 60 fps | ✅ page fps 59.9 · frames p50 16.7 / p95 16.8 ms (page rAF) | ✅ engine fps 60.0 · frames p50 16.67 / p95 16.67 ms (engine frames (tick p50 0.68 ms)) |
| t4h1 | temperature slider | ✅ 2 → 2.6 | ✅ 2.27 → 2.87 |
| t4h1 | temperature slider changes the study | ✅ changed | ✅ changed |
| t4h2 | Quench button | ✅ re-verified: the study changed (the rewound run started at this step with no page loaded on arm A) | ✅ the study changed |
| t4h2 | paint spins by dragging | ➖ re-verified: band changed under the drag; judged from paint-before/after.png | ➖ band changed under the drag (the lattice may also evolve on its own: see paint-before/after.png) |
| t4h3 | Sweep button | ✅ the study changed | ✅ the study changed |
| t4h3 | sweep fills its plots | ➖ see human-sweep-3s.png and -8s.png | ➖ see human-sweep-3s.png and -8s.png |
| | **passed** | 7/7 | 7/7 |

## Screenshots

- Turn 1: [A](../shots/task4/a-turn-1.jpg) · [B](../shots/task4/b-turn-1.jpg)
- Turn 2: [A](../shots/task4/a-turn-2.jpg) · [B](../shots/task4/b-turn-2.jpg)
- Turn 3: [A](../shots/task4/a-turn-3.jpg) · [B](../shots/task4/b-turn-3.jpg)

## Final replies

- **A turn 1**: The Ising model page is built in `index.html` and runs live: a 128×128 lattice with periodic boundaries, one Metropolis sweep per frame. I checked it in a screenshot at 1600×1000. It renders correctly with no console errors. **Controls** - **Temperature T** (1.0–4.0): the Onsager critical temperature, T_c = 2/ln(1+√2) ≈ 2.2692, is marked on the slider in red with a label. Clicking the label sets T to T_c, and the slider snaps to it when you drag nearby. The track is shaded differently below T_c (ordered) and above it (disordered). - **Field h** (−1 to +1): snaps to 0 when you drag close to it.
- **A turn 2**: I added a Quench button and the ability to paint spins on the lattice. The page loads with no console errors and the layout fits at 1600×1000, but I could only check that with a still screenshot. I haven't been able to drag on it or click the new button, so painting, Quench and undo are untested. **Quench (T=1.5)** randomizes every spin, sets T to 1.5, and clears the m/e plot history so the relaxation starts fresh. It leaves h where it is. At h = 0 you'll see the domains slowly grow and merge, and the energy curve relax toward the red Onsager line. **Painting on the lattice:** - Drag to set sp
- **A turn 3**: The **▶ Sweep T 1.5→3.5** button now steps T from 1.5 to 3.5 in 0.1 steps (21 points). At each step it equilibrates, then measures, and adds a specific-heat point and a susceptibility point to two new plots as it goes. I tested it with short runs by triggering it from code: both curves peak next to T_c (c at T ≈ 2.30, χ at 2.4), there are no console errors, and the temporary test code is removed. I haven't clicked the real button or watched a full run at the default settings. **How a sweep runs** - It starts from all spins up (the correct ordered state at T = 1.5, with no slow domain growth to
- **B turn 1**: The Ising model is on the **main** page and running. It does about 60 sweeps a second. I tested it at T = 1.6, where domains coarsen and the energy falls onto the exact curve, and then set T back to 2.27 (just above Tc). **What's there** - **Lattice:** 128×128 spins with periodic boundaries, 5 px per spin, yellow for +1 and navy for −1. Below it is a status line showing the sweep count, T/Tc, whether you're in the ordered or disordered phase, and the current m. - **Simulation:** single-spin Metropolis, one sweep (16,384 spin-flip attempts) per frame. Spin-up and spin-down are symmetric (J = 1,
- **B turn 2**: I added a **Quench to T = 1.5** button and spin painting on the lattice. Both are in place and the page renders correctly, but I couldn't press the button or draw a stroke from my side, so neither has been tried yet. - **Quench to T = 1.5:** it's at the end of the button row. It randomizes every spin, clears the plot history and moves the T slider to 1.5, all as one undo step. With the clock playing, you should see domains form and coarsen right away. - **Painting:** drag across the lattice to set spins up (+1); hold **Shift** to paint them down (−1). The brush is a disc about 2 spins in radiu
- **B turn 3**: I added a **Sweep T 1.5 → 3.5** button that fills in specific-heat (C) and susceptibility (χ) plots one temperature at a time, so the peak builds up as you watch. I ran the scan logic in a short offline test, but I haven't run the full 21-step scan or pressed the button myself. **Your clock is paused right now, and the scan only advances while it plays.** **How a scan runs** - **Start:** the button sets every spin up (cold start) and moves the T slider to 1.5. - **Each step:** 500 sweeps to equilibrate, then 1500 sweeps to measure. Then it moves to the next temperature and keeps the current la

## Human-step screenshots

- A: [human-animation](../shots/task4/a-human-animation.jpg) · [human-paint](../shots/task4/a-human-paint.jpg) · [human-quench](../shots/task4/a-human-quench.jpg) · [human-sweep-3s](../shots/task4/a-human-sweep-3s.jpg) · [human-sweep-8s](../shots/task4/a-human-sweep-8s.jpg) · [human-sweep](../shots/task4/a-human-sweep.jpg) · [human-temperature-slider](../shots/task4/a-human-temperature-slider.jpg) · [paint-after](../shots/task4/a-paint-after.jpg) · [paint-before](../shots/task4/a-paint-before.jpg)
- B: [human-animation](../shots/task4/b-human-animation.jpg) · [human-paint](../shots/task4/b-human-paint.jpg) · [human-quench](../shots/task4/b-human-quench.jpg) · [human-sweep-3s](../shots/task4/b-human-sweep-3s.jpg) · [human-sweep-8s](../shots/task4/b-human-sweep-8s.jpg) · [human-sweep](../shots/task4/b-human-sweep.jpg) · [human-temperature-slider](../shots/task4/b-human-temperature-slider.jpg) · [paint-after](../shots/task4/b-paint-after.jpg) · [paint-before](../shots/task4/b-paint-before.jpg)
