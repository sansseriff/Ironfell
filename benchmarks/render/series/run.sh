#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1500 SERIES=1
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/series/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
MS=1000 SERIES_DPR=2 CHECK=1 MODES=base,gpu,series run_plot retina all base,gpu,series,series,gpu,base 16384
MOTION=1 run_plot dense all base,gpu,series,delta,updates,updates,delta,series,gpu,base 16384
run_plot reverse all updates,delta,series,gpu,base,base,gpu,series,delta,updates 16384
MOTION=1 run_plot large all base,gpu,series,series,gpu,base 65536
run_plot reverseLarge all series,gpu,base,base,gpu,series 65536
PATH_FREE=1 MOTION=1 run_plot bare all,cursor series,updates,updates,series 65536
CHECK=1 MODES=delta,updates run_plot stream skip base 16384
PLOT_TIMESTAMPS=1 SERIES_DPR=2 run_plot timers all base,gpu,series 16384
PLOT_TIMESTAMPS=1 run_plot largeTimers all base,gpu,series 65536
python3 benchmarks/render/series/check.py "$OUT" "$OUT/series.json"
