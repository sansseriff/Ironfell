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
python3 benchmarks/render/many/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
export PLOT_WARMUP=1500
forward="" reverse=""
for n in 10 50 100; do
  for suffix in "" -live; do
    for layout in repair cpu gpu; do
      item=$layout-$n$suffix
      forward=${forward:+$forward,}$item
      reverse=$item${reverse:+,$reverse}
    done
  done
done
run_plot main all "$forward" 65536
run_plot reverse all "$reverse" 65536
PLOT_TIMESTAMPS=1 run_plot timers all "$forward" 65536
MANY_CHECK=1 run_plot poses skip cpu-10 65536
repeat=cpu-50-live,gpu-50-live,repair-50-live,cpu-100-live,gpu-100-live,repair-100-live
repeat=$repeat,gpu-100-live,repair-100-live,cpu-100-live,gpu-50-live,repair-50-live,cpu-50-live
MOTION=1 run_plot repeat all "$repeat" 65536
python3 benchmarks/render/many/check.py "$OUT" "$OUT/many.json"
