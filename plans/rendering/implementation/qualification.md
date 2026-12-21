# Scaling and correctness gates

Extend [existing qualification](../renderer-qualification.md) and
[the live harness](../../../benchmarks/render/coax3d/standalone/README.md).
These are proposed checks. Current results cover a subset.

* Pair equal viewport, camera, output color, DPR, AA, data, panel subscriptions,
  animation and feature settings. Record build identity and backend. Alternate
  order or isolate fresh launches for irreversible changes. Report cold,
  warm, CPU per presented frame, idle CPU per second, worker p50/p95,
  retired instructions where available, draw/pass counts, GPU timing
  where supported, upload bytes, peak and resident memory. Separate input
  latency, JIT and waits. Verify the expected number of accepted answers,
  changed objects and presents. A dropped update never counts as speed.
* Demand sweep with zero, one, 160, 10k and 100k objects and 1M plot samples.
  Hold visible count fixed while total grows. Then vary visible count with
  constant dirty count. Finally change one, 1%, and all rows at constant
  visibility. Repeat with two views, one sleeping. Inspect work against
  changed and visible counts separately. Compare dense throughput against
  a simple contiguous rebuild. Report break-even points for indexing.
* Empty steady state needs zero new passes, writes, jobs or target allocations
  after the required clear. Static present-only exposure reuses prepared
  content. One moving object must avoid unrelated mesh or plot scans.
  An unused 3D feature should leave counts unchanged on a 2D-only page.
  Hidden work remains live when read by a visible dependent. Hold a high-DPI
  resize and memory pressure run long enough to verify release and recovery.
* Compare every changed scene to a fresh rebuild and independent references
  at 1×, 2×, 5K, fractional pan, extreme coordinates, tiny contours,
  linear and sRGB blends, masks, SVG emoji, nested cameras, transparent
  crossing, device loss and reordered async results. Use exact IDs, topology,
  event logs and scientific sample values. For pixels isolate edges, interior,
  area and flicker. Keep the known three-pose one-step tolerance only for
  the direct-forward control. Document deliberate oracle differences.
* Run real WebGL2, WebGPU and native Metal. A native reduced-limit device
  catches some errors but cannot validate GL translation or presentation.
  Check 60 and 120 Hz when available. The 120 Hz budget is 8.33 ms elapsed.
  Retain the 0.5 ms simple synchronous work target as a separate diagnostic.
  Require ≥50% paired median total CPU reduction for animated Coax in the
  matched editor, report dispersion and tail regressions. The prior 36.8%
  fullscreen reduction used different coverage and does not pass this gate.

Before removing redundant transform writes, let the camera's awake tail
expire and verify a pure material edit, geometry edit, light change or
removal wakes exactly the affected cameras. In src/bevy_app/scene3d.rs
the content scan checks transform and highlight changes. Materialization
currently reinserts pose on recolor. Prove the wake with explicit causes
before optimizing the scan. Count scans of sleeping cameras, texture
commands and converted targets, including lazy pipeline creation in
src/vector/retained.rs. Include a matched-exposure stock PBR image diff
before any 3D coverage claim. The forward self-comparison cannot replace it.

## Component recomputation and interactive latency · 21 December 2026

Proposed checks for iron_engine WebGPU. Keep the current Chromium automatic
frame hold enabled where supported. Changes to that default require both
latency and whole-app energy evidence below.

### Refraction as the first component test

Use [Refraction](../../../core/demo/gallery/refraction.xml) with its fixed
domains. Preserve the public plot interface and examine the existing
[plot children](../../../core/iron_document/src/std/plot_line.xml) before
adding components. Authoring and computation boundaries need not coincide.
The [current kernel](../../../core/iron_document/src/std/plot.js) walks
series before placing marks. Separate dependent computations using Iron's
graph. A named output alone cannot prevent work inside a shared invocation.

* Move the angle. Update rays, readouts and the marker including its label.
  Inside the plot require zero series scans, tick generation, grid rebuilds
  and unchanged series uploads after warmup. Hide and restore the marker
  across total internal reflection without projecting the entire page.
* Change an index. Verify changed curve samples, critical line and marker
  against a cold evaluation. Preserve unrelated axes for fixed limits.
  Separately test autoscale where a mark can legitimately change the domain.
* Change dimensions or scales and verify dependent geometry updates. Test
  two placements at different sizes and a sleeping consumer that wakes
  directly at the latest state. Include the existing two-meter test from
  [instance cache](../../specs/instance-cache.md) and the [3D jacket
  checks](../../bitter-lesson/mission.md#first-3d-check--fine-grained-reactivity-on-the-coax-cutaway).

### Recorder independent of frame hold

Correlate input sequence, worker tick, model request and answer, graph
change, view redraw and submission. Keep a bounded history and freeze it on
bursts. Distinguish measured times from inferred deadlines. A MessageChannel
release is neither GPU completion nor display presentation. A sleeping view
is not a dropped frame. For a selected frame expose the triggering read,
executed computation, output change, projection fallback reason, recordings,
packed bytes and actual writes separately. Check overhead with recording
off, recording alone and the visible overlay. Include browsers without SAB.

### Decision rule for Chromium

Keep location of rendering, input coalescing and isolation fixed. Compare
automatic scheduling, the same worker policy with the wait disabled, current
frameHold=off, worker rAF and fixed late. Disabling the controller changes
playback timing too. Use repeated interleaved runs on verified 60, 120 and
144 Hz displays, including high DPR, cheap pans, expensive slider edits,
bursts of uploads, busy DOM and playback. Include runs long enough to see
repeated bursts. Use an independent visual input marker and presentation
trace or high-speed capture. Compare absolute input-to-visible latency,
tails, consecutive misses and relative DOM/canvas timing. A synchronized
pair of late frames is still late.

Only retire or disable the default if a replacement matches or beats the
best latency across representative loads and the incremental cost of
holding exceeds 30% of whole-app power. Estimate that share as
(P_hold − P_matched_without_wait) / P_hold using baseline-subtracted
whole-app power at equal useful output, including worker, page, GPU and
browser overhead. Report uncertainty, equivalent-duration energy and thermal
conditions. CPU time, spin duration and worker-only ratios are insufficient.
If attribution or latency remains uncertain, retain the default.
