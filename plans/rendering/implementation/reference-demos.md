# Reference documents for reactive rendering

20 December 2026 · Build after [the two-view proof](production-roadmap.md).
Ship each as an editable document, a short interaction script and a reproducible
measurement. Use normal ports, contexts and slots. Keep user edits in Store
transactions. Use JS kernels for algorithms and formulas for reversible controls.
Use the same document for the interactive experience and the test.

## First three documents, in order

1. **Planetary gearbox.** Start with a draggable crank, planet carrier, housing,
   shared gear geometry, an exploded 3D view and a linked 2D section and RPM plot.
   Implement kinematics in JS. Select the same part in either view. Drag, undo,
   change the ratio, hide the housing, then sleep and reopen the section.
   Scale stationary assemblies from 1k through 10k to 100k placements while
   holding moving parts and visible area fixed. Count touched records, uploads,
   command repairs and draws. A rigid movement preserves the mesh. Hiding a
   contiguous group should disable its drawing span without enumerating children
   where order permits. Include a shared child still needed by a second view.
2. **Gas laboratory.** Extend the piston with a second chamber, a reversible
   piston control, pressure gauge, histogram, linked pressure–volume plot and
   instanced particles. Keep the Rust example as a small numerical control.
   Run seeded fixed steps at 160, 10k and 100k particles. Compare positions,
   pressure and selected particle IDs after reset. Hide particles with the
   gauge visible, then hide both. Expect simulation without position transfer
   in the first case and no steps in the second with no other subscriber.
   Verify stale answers after reset cannot advance either output.
3. **Instrument bench.** Connect a JS signal generator to an oscilloscope,
   FFT, linked cursors and a 3D spectrogram. Start with two series and an
   overview and detail view. Grow to millions of samples in bounded rings.
   Append across wraparound while panning one view and freezing the other.
   Compare peaks with raw data, preserve gaps and extrema at each density,
   and measure bytes appended versus bytes rescanned. Hiding the last spectrum
   reader must stop FFT work. Freezing a trace creates one undoable edit.

## Follow-on stress cases

* **Grid operations.** Link a hierarchical schematic, map and simplified 3D
  substations to a JS network model. Operate a breaker, reconnect and undo.
  Check affected islands against a full solve. Count visits to independent
  islands and measure panning separately from topology changes.
* **Optical bench.** Drag a lens in either a 2D ray diagram or 3D assembly.
  JS emits ray batches, spot plots and detector intensity. Compare a known
  lens against analytic focal distance. Hide the detector and change wavelength.
  Verify stable lens geometry and demand-specific recomputation.

## Common controls

For each script compare a forced fresh preparation with retained execution at
identical settled times. Match resolution, camera, AA, shading and visible work
before using Bevy or Three.js as external controls. Check screenshots, picking,
undo, hidden edits, reload and device recovery. Include empty, sparse and
all-moving controls. Report cold and warm separately. Record visits, allocations,
bytes, CPU, retired instructions where available, GPU duration and latency
using [qualification](qualification.md). A reduction in visits alone is not
a frame-time result. Keep raw records and fixture seeds, omit private content.
