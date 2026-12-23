# Mixed playback frame profile · 18 December 2026

Historical Bevy measurements. Use the source revision below for ECS
instrumentation. TD-10.3 keeps the reports and offline analysis tools.

Open [the interactive profile](../results/frame.html) in a browser. Click a
bar to expand its children, or search the ranked list. The first view groups
calls by parent and sorts siblings by cost. Horizontal position does not
indicate order. Self time is the interval outside measured children. Tiny bars
remain in the list. Switch views to check ownership, process CPU, sampled call
stacks, browser tasks and GPU timestamps.

Iron c8fb5a5b, optimized wasm-bench, Bevy 0.20, M5, headless Chrome 158,
WebGPU, Metal, 1600 × 1000 at 1× with a 960 × 714 viewer. The private schema
28 coax project animates 3D pulses. An editor transaction adds a 28 × 14
magenta rectangle driven by the clock. During playback, two viewer images
differed at 812 pixels in the marker band and 23,632 in the camera band.
With just the marker fixed, the counts were 0 and 23,542. This measures
steady playback without interactions. The M2 and a 5K display remain untested.

## Where the worker spends time

Two diagnostic windows gave 278 entries and 603 named scope paths. The
executor times single-threaded system bodies, condition checks and deferred
commands. Timers also wrap nested schedules, extraction, the worker boundary
and selected Iron subroutines. Repeated names under one parent merge. Window
RPC boundaries gave 276 frames in the adjacent app counters. The graph uses
its own 278-entry denominator. Timers on vs off in the diagnostic binary
gave 4.79 vs 4.62 ms by median window mean, about 3.6% apparent overhead
including drift. Disabling timers leaves names and hooks installed.

The ownership view assigns each exclusive interval to the innermost named
system, separating nested schedules and executor scopes. Calls into libraries
stay with their caller. Of 4.822 ms mean elapsed per entry, Iron systems
including Vello took 2.771, Bevy systems 1.428 (including 0.444 in bevy_pbr),
condition checks and dispatch bookkeeping 0.082, deferred application 0.117,
unassigned schedule time 0.350 and other wrapper time 0.074 ms. Deferred
work includes mutations. Gaps include timing overhead, setup and dispatch.
The 2.623 ms render-world subtree includes both Iron and Bevy.

- **Reuse candidate.** [Vector preparation](../../../src/vector/hybrid.rs#L723)
  takes 1.244 ms, including 0.721 fills and 0.457 strokes. The separate
  display-list system takes 0.360 ms. Over 79 audited frames, 78 of 79
  post-cull visits per frame repeated the previous base transform and
  encoding inputs at that ordinal. One rectangle changed. The texture
  comparison ignores version by design. The camera pixels change. The
  knockout branch continues before incrementing the production emitted
  counter, so that counter reads 78. Repeated inputs alone do not prove
  independent reuse across clips, blends or destination changes.
- **Skipped in this test.** Both timeline sites together took 0.112 ms and
  returned unchanged 556 times. Selection overlay took 0.028 and tilemap
  index updates 0.002 ms. Skipping all four calls per frame gave identical
  settled viewer pixels at two different pinned poses. Off vs omitted was
  4.62 vs 4.52 ms with overlapping windows. This cannot establish a speedup,
  individual effects, correctness in other panels or safety during edits.
- **Required output.** Advance (0.211 ms), query handling (0.280), transparent
  pulse drawing and composition deliver the animation. Their current costs
  are open to optimization. The post-tool query check produced no request
  or publication in 278 entries, but edits can require it. Core3d (0.153)
  covers pass recording only. Preparation, extraction (0.336 for the whole
  sub-app), other passes and GPU execution are separate.

## Controls and limits

Four warmed 2.4 s windows per condition in mixed/fixed/fixed/mixed order
twice. Median window means on the original build were 4.783 vs 3.462 ms
worker elapsed, 1.365 vs zero vector encoding, 0.396 vs 0.093 display list
and 8.771 vs 8.339 ms total Chrome CPU per frame. The CPU ranges overlap
(8.39–9.91 vs 8.10–8.52). Holding the marker still removes animation work
too. This is a control for invalidation, not an estimate of achievable savings.

Chrome CPU uses CDP process deltas across cores. Pooling all 576 mixed
frames gives 6.91 ms renderer processes, 1.96 GPU service CPU and 0.10
other CPU. Worker elapsed includes waits. Neither worker elapsed nor GPU
execution can be added to these counters. A separate 4.2 s trace gives
non-idle V8 samples and partial RunTask CPU with thread timestamps. Of 4,987
page samples 4,785 were unresolved (program), as were 513 of 7,661 engine
worker samples. The trace cannot attribute every browser or driver cycle.

Separate timestamp windows captured 132 mixed vs 102 fixed submissions.
Median pass spans were 1.573 vs 0.852 ms, 18 vs 9 passes and 65,844 vs
13,860 bytes across 17 vs 13 writeBuffer calls. Timestamp-query was enabled
at device creation. Pass wrappers and readback ran after CPU measurements.
Pass endpoints overlap and may be quantized. No presentation or queue wait
is included. Counts exclude texture uploads and unobserved submissions.

**Next check.** Keep both renderers for a matched experiment. Retain stable
2D coverage across camera updates and moving foreground marks. Compare with
full rendering at the same poses including overlap, clipping, resizing,
camera and layer order changes. Measure total Chrome CPU, p95 worker time,
uploads and memory. Separately measure Bevy preparation by material change
and GPU service work. The 50% CPU target remains open.

## Reproduce

Use a clean checkout with assets, Bun, Playwright, Chrome on macOS, Rust
wasm32, matching wasm-bindgen, Python 3 and Pillow. Supply the same private
coax export via COAX_FIXTURE. Its SHA-256 starts with 3a6fa5da36918efd.
The viewer embeds full hashes, aggregates and window data. Keep raw traces,
screenshots and sources private. Run from the repository root. In one terminal
start the normal build and Vite.

```sh
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
bun run dev --port 5379 --strictPort --force
```

In a second terminal with COAX_FIXTURE exported, run this in a subshell.
Use a dedicated checkout since the served Wasm changes temporarily.

```sh
(
set -eu
: "${COAX_FIXTURE:?export an absolute path to the coax fixture}"
export OUT="$(mktemp -d)"
echo "$OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock-build"
TRACE=1 GPU=1 bun .claude/skills/run-iron/frame-profile.mjs
python3 benchmarks/render/frame/instrument.py "$OUT"
export CARGO_TARGET_DIR="$PWD/target"
(
  cd "$OUT/app"
  RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
    --no-default-features --features webgpu --target wasm32-unknown-unknown
  wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
)
trap 'cp "$OUT"/stock-build/ironfell* src-ui/wasm/webgpu/' EXIT
cp "$OUT"/bind/ironfell* src-ui/wasm/webgpu/
sleep 1
MODE=instrument bun .claude/skills/run-iron/frame-profile.mjs
python3 benchmarks/render/frame/trace.py "$OUT" > "$OUT/stacks.json"
python3 benchmarks/render/frame/pack.py "$OUT" "$OUT/frame.html"
)
PROFILE=wasm-bench BACKENDS=webgpu .claude/skills/run-iron/build.sh
```

The patcher uses a fresh git archive and a private copy of the cached ECS
crate. Its exact source matches and the packer's fixture checks intentionally
fail when instrumentation or scene assumptions change.
