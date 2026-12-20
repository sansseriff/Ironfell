# Independent review and remaining questions

Two fresh reviewers challenged the synthesis. Their objections changed
the roadmap. The following are tests to run, not measured conclusions.

* **Opus 5.5** argued for retaining Bevy. The editor handoff also paused
  the original host and lost panels. Measure render work separately, add
  a demand-gated Bevy arm, budget the portability spike and prototype
  typed batches independently. Keep the user's 50% matched CPU objective.
  Do not ask the renderer alone to meet it if attribution rules that out.
* **Astra 6.3** identified a hidden wake dependency on pose insertion, a
  potential state loss across restart of a shared worker, and residual
  command and converted-image scans. The producer test now checks ordered
  Float32 bits for every frame and includes a strided subset. The camera,
  restart and scan risks have explicit checks in the implementation plan.

## Questions that change the decision

1. Does an editor with all panels live still benefit after controlling
   target size, host ticks, shader quality and browser presentation? Count
   wake causes first. Avoid subtracting unrelated timing medians.
2. Can the current spatial index retain ordered visibility through pan
   without visiting all occurrences or losing filter extents? Compare
   camera-only replay, ordinary redraw and raster cache at high DPI.
3. How much of a jacket recolor begins in code-model output generation?
   Test unchanged named outputs and geometry revisions before moving any
   more work between engines.
4. Can the existing JS runtime publish binary data under backpressure
   with correct time, event delivery, selection and worker recovery? Measure
   a real Store consumer, the native bridge and the GPU upload.
5. Which output differences matter at thin edges, color emoji, nested
   transparency and high zoom? Use test-specific oracles before choosing
   coverage algorithms. Which PBR features actually need a second backend?
6. Where is the first measured bottleneck that requires new infrastructure?
   If local changes meet the goals, stop there and remove duplicate probes
   when their controls are no longer needed.
