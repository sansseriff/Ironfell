# Fourier playback in iron_engine

21 December 2026, build 974a3d83. Run from the root with a local editor.

```sh
BASE=http://localhost:5379/Ironfell/ bun .claude/skills/run-iron/retained-fourier.mjs
```

[Harness](../../../.claude/skills/run-iron/retained-fourier.mjs) · [Adapter measurements](../results/fourier/summary.json).
Each run writes raw gzip JSON in .agents/fourier with tick traces, page rAF
timestamps relative to page origin, independent adapter timing and counters.
Use OUT for a different directory. Clock times in ticks are epoch ms.

Chrome 158 headless on Metal, WebGPU worker, default Chromium scheduling,
1800×1120 at 2×, 60 Hz callbacks. The demo has no animation clip. Each
disposable context adds a looping linear two-second clip to the time slider
via an edit transaction. Square wave, nine harmonics. The fixed cursor
control keeps the plot cursor at 0.36 while the phasors, connector and
readout animate. Closing the timeline changes the layout too. Compare
the whole configuration, without treating the difference as an exclusive
timer for a single function.

Two six-second windows per condition, reversed order, 732 light trace
ticks each. Stats and trace requests have different boundaries, so the
adapter can include extra ticks. Mean elapsed ms per traced tick follow.

| Timeline | Cursor | Graph incl. model | Projection | Composition | Submit | Total incl. other |
|---|---|---:|---:|---:|---:|---:|
| Open | Moving | 1.86 | 2.04 | 1.15 | 0.036 | 5.16 |
| Closed | Moving | 1.82 | 1.18 | 1.10 | 0.034 | 4.21 |
| Open | Fixed | 0.47 | 2.27 | 1.04 | 0.036 | 3.89 |
| Closed | Fixed | 0.43 | 1.35 | 1.01 | 0.035 | 2.90 |

The first open, moving run with the recorder disabled had a 5.00 ms adapter
median. Light recording gave 4.94 and 5.21 ms, detailed recording 5.03 ms
in a shorter window. The worst light tick took 7.34 ms, including 3.46 ms
in graph work, of which 1.93 ms was collecting model replies. That includes
wait and decoding. It doesn't directly time JavaScript. No sustained
page callback gaps appeared. These are wall times, with no GPU completion
or physical presentation measurement.

## Where to remove work

1. [Projection](../../../engine/panels.rs#L153) ran once for Fourier every
   tick plus once for the visible timeline. Its ruler group falls outside
   the local patch path. The timeline adds about 227 placements per tick.
   Test stable ruler geometry and dynamic playhead updates independently.
2. Moving the cursor issued one partial sum plot query per redraw. Fixed
   issued zero. [The kernel](../../../core/iron_document/src/std/plot.js#L270)
   walks both 801-point series before computing the cursor. Give cursor
   evaluation only the projection and cursor inputs. Test zero path
   generation on time changes and correct regeneration on harmonic edits.
3. The first reported Fourier fallback with a moving cursor was the code
   model on 660/732 ticks and the tip ellipse on 72. Fixing the cursor
   exposed the clipped harmonic radius on 660 ticks instead. A
   [clipped leaf](../../../engine/projection.rs#L313) lacks the inherited
   transform required by refresh. Preserve clip ancestry and track visibility
   transitions explicitly. Compare incremental output to cold rendering.
4. Packed bytes jumped above 500 KB on 48/366 ticks in the first moving
   window. These ticks averaged 4.87 ms versus 5.02 ms otherwise. Check
   [positional batch reuse](../../../core/render/mesh.rs#L484) around
   visibility changes, but these spikes alone didn't predict slow ticks.
