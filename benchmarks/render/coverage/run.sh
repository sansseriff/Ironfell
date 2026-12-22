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
python3 benchmarks/render/coverage/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
export PLOT_WARMUP=1200 COVERAGE_PROBE=1
a=cpu-100-base,gpu-100-base,cpu-100-one,gpu-100-one,gpu-100-all,cpu-100-ten,gpu-100-ten,cpu-100-live,gpu-100-live
b=gpu-100-live,cpu-100-live,gpu-100-ten,cpu-100-ten,gpu-100-all,gpu-100-one,cpu-100-one,gpu-100-base,cpu-100-base
x=cpu-100-two,cpu-100-four,cpu-100-clip1,cpu-100-clip2,cpu-100-clip4,cpu-100-tight,cpu-100-wide,cpu-100-stack,cpu-100-spread
y=cpu-100-spread,cpu-100-stack,cpu-100-wide,cpu-100-tight,cpu-100-clip4,cpu-100-clip2,cpu-100-clip1,cpu-100-four,cpu-100-two
PLOT_TIMESTAMPS=1 run_plot forward all "$a,$x" 65536
run_plot main all "$a,$b" 65536
PLOT_TIMESTAMPS=1 run_plot backward all "$y,$b" 65536
run_plot reverse all "$b,$a" 65536
COVERAGE_CHECK=1 run_plot poses skip "$a,$x" 65536
MS=6500 COVERAGE_CYCLE=1 PLOT_TIMESTAMPS=1 run_plot cycle all cpu-100-base,cpu-100-stack 65536
bash benchmarks/render/coverage/area.sh >"$OUT/area.json"
python3 benchmarks/render/coverage/check.py "$OUT" "$OUT/coverage.json"
