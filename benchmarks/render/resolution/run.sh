#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1250 SERIES=1 PATH_FREE=1
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/resolution/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
MS=950 LOD_CHECK=1 run_plot poses all series,pixel,half 65536
MOTION=1 run_plot dense all series,pixel,half,updates,livePixel,liveHalf,liveHalf,livePixel,updates,half,pixel,series 65536
run_plot reverse all liveHalf,livePixel,updates,half,pixel,series,series,pixel,half,updates,livePixel,liveHalf 65536
SERIES_DPR=2 LOD_CHECK=1 run_plot retina all series,pixel,half,half,pixel,series 65536
LOD_ZOOM=16 run_plot zoom all half,pixel,series,series,pixel,half 65536
run_plot small all series,pixel,half,half,pixel,series 16384
PLOT_TIMESTAMPS=1 run_plot timers all series,pixel,half,updates,livePixel,liveHalf 65536
PLOT_TIMESTAMPS=1 SERIES_DPR=2 run_plot timers2 all half,pixel,series 65536
PLOT_TIMESTAMPS=1 LOD_ZOOM=16 run_plot timersZoom all half,pixel,series 65536
LOD_SWEEP=1 run_plot sweep all series,pixel,half,half,pixel,series 65536
python3 benchmarks/render/resolution/check.py "$OUT" "$OUT/resolution.json"
