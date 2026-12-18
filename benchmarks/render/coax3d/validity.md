# Live coax · what can survive a frame?

Keep Bevy's normal path. Defer live [prepared phase replay](delta.md).
Even freezing the camera made a small difference relative to run variation.
For edit latency the strongest lead is upstream of Bevy, at the component boundary.

## Playback

M5, headless Chrome 158, WebGPU, wasm-bench, one sample. Fresh browser per
pixel ratio, 1600×1000 CSS window, 960×714 viewer. The embed used 1000×330
of a 1024×384 target at 1× and 2000×660 of 2048×704 at 2×.
Each row gives the median of three warmed three-second windows. Order was
live, frozen, frozen, live, live, frozen. CPU sums Chrome process CPU via
CDP divided by renders. Worker and render-world columns are medians of
window p50 elapsed times, nested and measured on a different basis from CPU.

| View | CPU ms/render | Range | Worker ms | Render update ms |
|---|---:|---:|---:|---:|
| 1× live | 7.597 | 6.37–7.62 | 3.01 | 1.055 |
| 1× frozen | 7.453 | 7.09–7.49 | 3.23 | 0.860 |
| 2× live | 7.335 | 6.61–7.85 | 3.27 | 1.125 |
| 2× frozen | 7.033 | 6.03–7.42 | 3.04 | 0.890 |

Disabling EmbedCam before extraction left the clock, signal answers,
scene updates, compositor and presentation running. Screenshot pairs
showed motion before and after, zero changed pixels while frozen. This
deliberately breaks animation. The 1.9% and 4.1% differences give a rough
sense of opportunity, with overlapping ranges and drift. They establish
neither a repeatable speedup nor a ceiling on broader changes. The 50%
total CPU target remains open. Next separate the common worker cost from
presentation using the same live graph with offscreen output and with
submission suppressed, counting signal answers and renders in each case.

## Phase validity

After timing, restore the camera and trace 180 frames at each resolution.
Across all 179 transitions per run, the seven opaque cutaway draws kept
their tracked inputs and bin keys. Camera, light, targets and mesh handles
stayed stable. No physics or cutaway answer arrived during playback.
All four transparent pulses moved every time. Material handles changed
on 51 transitions, sort distances on 93 and 94 respectively, actual
transparent order once per run. Zero transitions had identical scene inputs.

WebGPU draw commands stayed stable, but both 3D passes changed resources
in view and mesh slots 0 and 2 on every transition. Across the editor
each frame had 19 bind group creations, 13 buffer writes totaling 13,860
bytes, seven render passes, two compute passes and two submits. Hooks
compare object identity and visible binding descriptors, falling back
to identity for groups created before tracing. They cannot verify buffer
contents or infer fresh backing allocations.

A future cache could keep opaque membership and draw ranges, resolve
current view and mesh bindings at draw time, and update transparent
depth and order when transforms change. Replaying old bindings verbatim
has no correctness evidence here. We did not replay the live scene.

## Paused document edits

Pause playback, then change frequency, length and cable in sequence,
waiting 850 ms each. Reset between variants. Idle windows drew no frames.
The existing cutaway kernel takes a whole physics record. A nested record
bypasses the direct query chaining recognized by query::links. Use it as
a control for projecting only T, Th, Tc, eps and cable into the same kernel.

| Edit | Original cutaway MB | Nested full MB | Five fields MB | Rebuild requests in each variant |
|---|---:|---:|---:|---:|
| Frequency | 3.60 | 3.60 | 0 | 0 |
| Length | 3.60 | 3.60 | 3.60 | 4 |
| Cable | 3.78 | 3.78 | 3.78 | 8 |

Both resolutions agreed. Sizes count reserialized incoming JSON answers,
including potential memo hits. Rebuild counts sum early and late requests,
which can repeat a node. Neither metric measures GPU upload volume.
SHA-256 of the returned or retained cutaway scene matched the original
after every edit. With five fields, frequency sent no cutaway answer.
Changing scheduling alone left the large response intact. Both nested
variants received two signal answers per edit versus one originally.
Keep the wrapper experimental. These isolated edits do not measure
continuous drag latency or establish the cause of duplicate answers.

Next test [3D components](../../../plans/specs/component-3d.md) through
normal query chaining. Wire named outputs to separate reusable geometry,
colour and transforms. Require zero cutaway answers on frequency while
pulses still update, a small parameter update on length with geometry
resident where possible, and rebuilds confined to affected cable parts.
Compare continuous drag latency and final images against the original.

## Reproduction

Use the same private schema 28 fixture from [the baseline](../coax.md).
Keep documents and screenshots local. The edits use the editor transaction
API on disposable, unsaved copies and leave the source unchanged.

```sh
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
# In another shell with COAX_FIXTURE set
export BASE=http://localhost:5379/Ironfell/ PROBE3D=1 GRAPH_TRACE=1 VALIDITY=1
export MS=3000 RUNS=6 OUT="$(mktemp -d)"
for d in 1 2; do
  DPR=$d SHOTS="$OUT/$d-" bun .claude/skills/run-iron/coax-cpu.mjs > "$OUT/$d.json"
done
python3 benchmarks/render/coax3d/check_validity.py "$OUT"
```

[1× run](../results/validity-1.json) · [2× run](../results/validity-2.json)
· [Harness](../../../.claude/skills/run-iron/coax-cpu.mjs) · [Checks](check_validity.py)
· [Rust observations](validity.rs) · [WebGPU observations](validity.js).
The Wasm hash covers the binary. The JS hooks are separate wasm-bindgen
modules in the probe build. Restore the normal WebGPU build without
EXTRA_FEATURES after testing.
