#!/bin/bash
# From the repository root with Vite serving the stock wasm-bench WebGPU build.
set -euo pipefail
: "${COAX_FIXTURE:?export the path to the private coax project}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target" MS=1700
echo "Private capture directory $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
mkdir "$OUT/app"
git archive HEAD | tar -xf - -C "$OUT/app"
mv "$OUT/app/assets" "$OUT/empty"
ln -s "$PWD/assets" "$OUT/app/assets"
python3 benchmarks/render/plot/patch.py "$OUT/app"
(cd "$OUT/app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
  --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
cp -R "$OUT/bind/" src-ui/wasm/webgpu/
sleep 1
run_plot() {
  MODE="$1" SCENES="$2" ORDER="$3" SAMPLES="$4" bun .claude/skills/run-iron/plot.mjs
}
MOTION=1 run_plot A all,cursor,pixel base,shared,bands,shift,resident,resident,shift,bands,shared,base 2048
run_plot B pixel,cursor,all resident,shift,bands,shared,base,base,shared,bands,shift,resident 2048
run_plot dense cursor,pixel,all base,resident,resident,base 16384
CHECK=1 MODES=base,resident run_plot reverse all,pixel,cursor resident,base,base,resident 16384
CHECK=1 run_plot poses skip base 2048
cp -R "$OUT/stock/" src-ui/wasm/webgpu/
sleep 1
CHECK=1 MODES=base run_plot stock all,cursor,pixel base,base 2048
python3 benchmarks/render/plot/check.py "$OUT" "$OUT/plot.json"
