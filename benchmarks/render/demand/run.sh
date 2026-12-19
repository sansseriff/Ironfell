#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1200 FRAGMENTATION=1 MULTISCALE=1 SERIES=1 PATH_FREE=1
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/demand/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
export PLOT_WARMUP=2000 VIEW_LEVELS=1
a=fixed-smooth,auto-smooth,lazy-smooth,fixed-smooth-1,auto-smooth-1,lazy-smooth-1,fixed-smooth-100,auto-smooth-100,lazy-smooth-100
b=lazy-smooth-100,auto-smooth-100,fixed-smooth-100,lazy-smooth-1,auto-smooth-1,fixed-smooth-1,lazy-smooth,auto-smooth,fixed-smooth
run_plot main all "$a,$b" 65536
LOD_SWEEP=1 run_plot sweep all fixed-smooth,auto-smooth,lazy-smooth,lazy-smooth,auto-smooth,fixed-smooth 65536
PLOT_WARMUP=2800 MS=1600 run_plot pulses all fixed-pulse,auto-pulse,lazy-pulse,lazy-pulse,auto-pulse,fixed-pulse 65536
PLOT_WARMUP=2700 PLOT_TIMESTAMPS=1 run_plot gpu all fixed-smooth,auto-smooth,lazy-smooth,fixed-pulse,auto-pulse,lazy-pulse,lazy-pulse,auto-pulse,fixed-pulse,lazy-smooth,auto-smooth,fixed-smooth 65536
DEMAND_CHECK=1 run_plot poses skip lazy-smooth 65536
python3 benchmarks/render/demand/check.py "$OUT" "$OUT/demand.json"
