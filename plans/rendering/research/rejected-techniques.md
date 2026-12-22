# Decisions against adoption

| Candidate | Reason | Evidence that would reopen the decision |
|---|---|---|
| Second adaptive graph or renderer-owned editable world | Duplicates invalidation and introduces competing authority over edits, preview and time. | A concrete missing dependency that cannot be expressed or efficiently consumed after extending Iron's existing graph. |
| One entity or reactive leaf per sample or particle | Incurs identity, scheduling, serialization and observer costs where individual editability is absent. | A component genuinely needs independently authored, undoable objects. Use nodes for those items. |
| General ECS scheduler | Empty workloads should have no per-feature dispatch. Typed columns, events and demand-driven steps cover the proposed simulation. | Multiple real producers require dynamic component joins and profiling supports a shared implementation. |
| Port all Rive or ThorVG code | Backend-specific rasterization, authoring and compatibility work would dominate delivery. | A measured unsolved quality gap with a smaller reusable implementation or maintained library. |
| New CPU strip generation on every pan | Repeats work for unchanged local geometry. | A density regime beats retained replay after measuring total CPU and quality. |
| Mandatory PLS, compute or GPU-driven visibility | Breaks portable WebGL2 or raises the small-scene floor. | An optional tier wins on real dense content and its cost disappears when unused. |
| Global sorting or blanket material batching | Breaks ordered blending, interleaved views and clips. | A proven independent run or opaque phase with equivalent pixels and picks. |
| Every layer cached as pixels, arbitrary admission countdowns | Memory, resampling and invalidation vary with scale and view count. | Measured reuse plus explicit sampling quality and residency bounds. |
| Universal 4× MSAA or FXAA | The cost and errors depend on resolution, format, geometry and resolve route. | Matched devices and content show a clear default, with controls for exceptions. |
| Immediate Bevy removal or custom full PBR | Incomplete feature parity, unmatched workloads, three target surfaces and insufficient attribution. | See the [production gates](../implementation/qualification.md). |
