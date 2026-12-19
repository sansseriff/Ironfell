#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1300 FRAGMENTATION=1 MULTISCALE=1 SERIES=1 PATH_FREE=1
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/fragmentation/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
MS=900 FRAG_CHECK=1 run_plot poses all repair-128,cpu-128,gpu-128 65536
static=repair-128,cpu-128,gpu-128,gpu-128,cpu-128,repair-128
live=repair-128-live,cpu-128-live,gpu-128-live,gpu-128-live,cpu-128-live,repair-128-live
MOTION=1 run_plot main all "$static,$live" 65536
run_plot reverse all gpu-128-live,cpu-128-live,repair-128-live,repair-128-live,cpu-128-live,gpu-128-live,gpu-128,cpu-128,repair-128,repair-128,cpu-128,gpu-128 65536
run_plot growth all repair-0,repair-8,repair-32,repair-128,repair-128,repair-32,repair-8,repair-0 65536
MULTI_PULSES=1 run_plot pulses all "$live" 65536
LOD_SWEEP=1 run_plot sweep all "$static" 65536
PLOT_TIMESTAMPS=1 run_plot timers all repair-128,cpu-128,gpu-128,gpu-128-live,cpu-128-live,repair-128-live 65536
MULTI_PULSES=1 PLOT_TIMESTAMPS=1 run_plot pulseGPU all repair-128-live,cpu-128-live,gpu-128-live 65536
FRAG_CHECK=1 FRAG_REPLAY=1 run_plot replay skip repair-0 65536
python3 benchmarks/render/fragmentation/check.py "$OUT" "$OUT/fragmentation.json"
