# Refraction plot dataflow in iron_engine

21 December 2026 · Source review at Iron `bb2cd6ecbe9d`. These are proposed checks, with no timing claims.

**Split the reads before the JS call.** Keep one public `std:plot` and use Iron's existing graph
to schedule its internal computations. First isolate the marker and its label. An angle drag
should cost the same inside the plot whether the curve has 179 samples or 179,000.

## Two paths from the angle to the curve

[Refraction](../../../core/demo/gallery/refraction.xml#L51-L56) fixes x at 0–90 and y at 0–100.
The 179 incident angles and grey diagonal are independent of the slider. The indices determine
the Snell curve and critical line. The angle selects one labelled mark, or an empty list during
total internal reflection (TIR). The plot cursor is disabled. Optimizing cursor interpolation misses this case.

1. In [plot.xml](../../../core/iron_document/src/std/plot.xml#L82-L98), `$ys_raw` concatenates
   series, columns, mark ordinates and horizontal lines. Even with both y limits set,
   `$yu` reads the extrema, and the kernel's `y_plain` reads `$yu`. An unchanged unit can
   hide a scan. Count visits in the document evaluator as well as in JS.
2. [The input record](../../../core/iron_document/src/std/plot.xml#L171-L175) bundles marks with
   both series, scales and overrides. [plot.js](../../../core/iron_document/src/std/plot.js#L176-L349)
   measures ticks, builds paths, places marks and scores legend corners against series points
   in one run. Selecting only `markLabels` from the result saves none of that invocation.
   [plot_line](../../../core/iron_document/src/std/plot_line.xml#L12-L19) already has a direct
   linear stroke path for eligible child columns. Refraction uses the parent's inline series.

## What to borrow from the runtimes

- Vega [Pulse](https://github.com/vega/vega/blob/ff3260a5818a8aad81287f0c0fa27ef53a66a30e/packages/vega-dataflow/src/Pulse.js#L300-L343) records modified fields.
  [Encode](https://github.com/vega/vega/blob/ff3260a5818a8aad81287f0c0fa27ef53a66a30e/packages/vega-encode/src/Encode.js#L46-L77) distinguishes adds and removals from updates,
  includes reflow when parameters change and stops propagation on empty output.
  Treat TIR as marker membership changing, ordinary motion as coordinates and text changing.
  A single shared parameter containing the entire plot would still invite full reflow.
- Observable [scheduling](https://github.com/observablehq/runtime/blob/e44265215eb6cf1190ae836c3b1f9b236e83e289/src/runtime.js#L93-L158) restricts work to reachable variables,
  then orders the affected closure by indegree. [Evaluation](https://github.com/observablehq/runtime/blob/e44265215eb6cf1190ae836c3b1f9b236e83e289/src/runtime.js#L211-L281)
  checks a captured version before accepting asynchronous work. Demand can prune a hidden
  placement. It cannot skip statements inside a reachable cell. Reject late answers after resize
  or undo even if their placement still exists.
- Solid [writes](https://github.com/solidjs/solid/blob/0af2c2b4dc5f7da8022c16563c25d0687f68aff3/packages/solid/src/reactive/signal.ts#L1329-L1352) compare values before notifying observers.
  [Pending descendants](https://github.com/solidjs/solid/blob/0af2c2b4dc5f7da8022c16563c25d0687f68aff3/packages/solid/src/reactive/signal.ts#L1635-L1662) can check upstream computations first.
  Compare the small resolved projection by value. Fresh JS record identity would wake every
  consumer, and deep comparison of every sample would itself violate the drag budget.
- Svelte [reconciles reads](https://github.com/sveltejs/svelte/blob/25b9f812c7b3e57ca7b35a4e7518ed5361a47b59/packages/svelte/src/internal/client/runtime.js#L939-L1017) by retaining a matching prefix,
  recording versions and updating subscriptions. Let fixed and automatic domains read
  different inputs. Eagerly assembling all inputs before a conditional defeats this technique.
  Test switching back to automatic limits so dropped dependencies are restored.

## Proposed boundaries behind the existing ports

1. For fixed linear limits derive the projection from the bounds when units are unambiguous,
   as in Refraction. Keep displayed units distinct from scale units. For autoscale or mixed
   units combine cached per-series extrema with mark and line extrema in code. Preserve
   empty, nonfinite and log filtering rules. Only changed effective bounds or units wake layout.
2. Have layout own tick measurement, margins and grid. Publish a compact projection with
   final area, scale kinds, SI, plain and transformed endpoints. Share the existing JS mapping
   math across consumers. Preserve the echoed view used for live pan while answers are pending.
3. Give marker placement only that projection, marks and their offsets. Keep the original
   pre-filter index for `m0` and its drag override. Return ring and label together, including
   two empty lists on TIR. Route label edits through the existing document transaction.
   Keep legend offsets separate. Automatic legend placement legitimately depends on curve points.
4. Feed each path its own samples, style and projection. Give reference lines their own
   projection and line inputs. Scope results by placement and accepted input revision.
   Never display a mark computed against a different layout from its curve. Avoid a second JS scheduler.

## Next check in iron_engine

Run the [component qualification](../implementation/qualification.md#refraction-as-the-first-component-test)
against a cold evaluation at the same inputs. Record reads, samples visited, bytes sent to JS,
kernel runs, changed outputs, projection scope and GPU writes separately.

| Warm edit | Expected evidence |
|---|---|
| Drag angle through TIR and back | Correct ring, label and saved offset. Zero series visits or transfers, tick runs, grid rebuilds, series uploads or page-wide projection. |
| Change either index | Curve gaps, critical line, marker and legend agree with cold output. Fixed axes and diagonal stay reusable. |
| Move a mark inside then beyond automatic bounds | Reuse layout while extrema hold. Reproject when the domain expands or shrinks. |
| Resize one of two placements, change scale, wake the other | Correct independent margins and paths. Sleeping placement skips intermediate work and wakes at the latest state. |
