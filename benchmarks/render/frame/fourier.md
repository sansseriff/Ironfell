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

## Retained follow-up, 21 December 2026

Both sides use iron_engine. Baseline for drags is 1320e9bb. For playback
use the original windows above and [new adapter summary](../results/fourier/retained.json).
Same Chrome worker setup and default scheduler. In the two timeline-open,
moving-cursor windows, 737 light ticks averaged **2.40 ms** elapsed
(previously 5.16). Graph 0.753, projection 0.389, composition 1.103,
submit 0.045 ms. All ten windows produced zero code model requests and
zero whole-page projections. The two moving windows still averaged 323
placements and about 126 KB of batch work per tick. Composition is now
the largest measured stage. This is elapsed worker time, excluding browser
presentation, and says nothing directly about total energy or CPU time.

### Real pointer input

Run `BASE=http://localhost:5379/Ironfell/ bun .claude/skills/run-iron/fourier-input.mjs`
against the Vite editor. The script writes PNGs and gzip traces under
.agents/fourier-input. Chrome headless, 2560 × 1440 CSS pixels at 2×,
5120 × 2880 backing canvas. Three sweeps each. One run per build.
Each pair below is original → retained. Times are for ticks redrawing Fourier.
Batch bytes count geometry prepared, not measured GPU bus traffic.

| Input | Median ms | p95 ms | Requests | Full projections | Batch bytes/redraw |
|---|---:|---:|---:|---:|---:|
| Time, N = 9 | 3.69 → 1.38 | 4.56 → 1.87 | 241 → 0 | 242 → 0 | 245840 → 127232 |
| Harmonics | 8.33 → 7.42 | 11.27 → 9.15 | 118 → 118 | 119 → 59 | 593652 → 98668 |
| Time, N = 24 | 4.45 → 1.74 | 5.38 → 2.36 | 244 → 0 | 245 → 0 | 275166 → 160768 |

The four final Fourier panel crops matched exactly in RGB including the
additional sandbox diagnostic. That diagnostic counted 164 evaluations
before and zero after. It did not run during the primary timing windows.
The slowest N = 9 redraw nevertheless increased from 8.70 to 14.22 ms.
Neither the median nor an endpoint image rules out isolated stalls or
intermediate visual differences.

The harmonics control snaps to integers. In both builds 144 pointer steps
gave 145 ticks and only 60 Fourier redraws. On the new build, 49 intervals
exceeded 33 ms, the longest was 83 ms, and the 60 redraws spanned 2.44 s.
The longest engine tick including ticks without a redraw was 12.10 ms.
This can look like 25 Hz even at 60 Hz input. It does not establish what
the user's display presented. Next correlate actual input values with
redraws and compositor presentation on the affected display. Profile the
two model requests per change and incrementally splice repeat membership
before considering any change to scheduling.

### Computation boundaries

[Plot wiring](../../../core/iron_document/src/std/plot.component.js) retains its
public ports. The axes job measures tick labels, selects a scale-specific
step, publishes keyed visible label rows, combined grid and tick paths,
and a measured coordinate frame. The series job consumes the frame and
sample inputs to produce paths and legend. Both use plot_space.js.
Fixed-domain cursor interpolation and mark positioning run in the document
graph. A changed size or automatic bounds may invalidate both jobs.
User-composed layers have separate frame and style ports. Some still
forward the entire frame to plot_layer. A label override can still affect
the series job.

The renderer indexes occurrences and descendant ranges, refreshes affected
placements under their clip scopes, and keeps dormant leaf slots. Existing
opacity layers can update in place. New layer boundaries, unsupported
transforms and changed repeat membership can still force projection.
Geometry slices reuse immutable sources and local transforms in paint
order, with compaction when fragmentation grows. This saves packing work
but still walks placements on a redraw.

## Incremental collections

iron_engine on the same 5120 × 2880 worker test. The earlier retained
drag and this run both changed N 59 times. Across the drag, 37 rows
entered, 22 left and 790 were retained (summed across edits). Page
projections fell from 59 to zero. Total projection time including local
edits fell from 79.585 to 20.235 ms. Redraw tick median moved from
7.42 to 6.50 ms, p95 from 9.15 to 8.36 ms. The latter still exceeds a
120 Hz interval. There were 47 redraw gaps over 33 ms. These are single
runs and do not measure presentation or guarantee a particular frame rate.
The four endpoint crops matched the previous build exactly in RGB.

Changes::collection_orders uses the existing single drain. Each page
compares the final ordered keys with its own rows. Only added rows need
projection. A moved row carries its existing recordings, with ordinary
value changes patched independently. Adjacent empty groups retain their
insertion offsets. The fast path still reads the changed collection order,
moves a vector suffix and rebuilds page lookup indices. This is not a
constant-time update. Unsupported nested changes, masks, inherited
effects, raster pages and mixed structural changes can use full projection.
The editor checks keyed paint order, emptying and refilling at 1× and 2×.
Next measure indexing cost as unrelated page size increases.
