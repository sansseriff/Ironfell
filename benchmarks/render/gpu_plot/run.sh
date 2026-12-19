#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1500
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/gpu_plot/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
export MODES=base,gpu,stream,delta,upload
CHECK=1 run_plot poses skip base 2048
MOTION=1 run_plot small all base,gpu,stream,delta,upload,upload,delta,stream,gpu,base 2048
run_plot small2 all upload,delta,stream,gpu,base,base,gpu,stream,delta,upload 2048
MOTION=1 CHECK=1 run_plot dense all base,gpu,stream,delta,upload,upload,delta,stream,gpu,base 16384
run_plot dense2 all upload,delta,stream,gpu,base,base,gpu,stream,delta,upload 16384
MOTION=1 run_plot cursor cursor base,gpu,gpu,base 16384
PLOT_TIMESTAMPS=1 run_plot timers all base,gpu,stream,delta,upload 16384
PLOT_CLIP=1 run_plot clip skip base 2048
python3 benchmarks/render/gpu_plot/check.py "$OUT" "$OUT/gpu_plot.json"
