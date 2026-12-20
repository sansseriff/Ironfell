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
