#!/bin/zsh
# Run from repository root, Vite already running. No captured content in results.
set -eu
: ${BASE:?Set the Vite origin including /Ironfell/}
: ${COAX_FIXTURE:?Set a path to the private coax fixture}
private=$(mktemp -d)
export CHECK="$private/" PROBE3D=1 MS=1800 COUNTERS="$private/counters"
driver=.claude/skills/run-iron
crate=benchmarks/render/coax3d/standalone
cc -O2 "$crate/counters.c" -o "$COUNTERS"
RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --locked --profile wasm-bench -p iron_engine --features coax-probe --target wasm32-unknown-unknown
wasm-bindgen --out-dir .agents/coax-viewer --web target/wasm32-unknown-unknown/wasm-bench/iron_engine.wasm
trap 'PROFILE=wasm-bench BACKENDS=webgpu "$driver/build.sh"' EXIT
PROFILE=wasm-bench BACKENDS=webgpu EXTRA_FEATURES=coax-probe "$driver/build.sh"
LIFECYCLE=seed bun "$driver/coax-cpu.mjs" > "$private/setup.json"
PIXELS=1 bun "$driver/coax-viewer.mjs" > "$private/pixels.json"
for i in 1 2 3 4; do
  if (( i % 2 == 0 )); then
    REVERSE=1 bun "$driver/coax-viewer.mjs" > "$private/lean$i.json"
  fi
  REPLACE_WORKER=1 bun "$driver/coax-cpu.mjs" > "$private/host$i.json"
  if (( i % 2 == 1 )); then
    bun "$driver/coax-viewer.mjs" > "$private/lean$i.json"
  fi
done
SHIFT_BRIDGE=1 REPLACE_WORKER=1 bun "$driver/coax-cpu.mjs" > "$private/shift.json"
cat "$private"/{host,lean}{1,2,3,4}.json > "$private/measurements.jsonl"
python3 "$crate/check.py" "$private/measurements.jsonl"
echo "Results in $private. Archive only measurements.jsonl, shift.json and pixels.json."
