#!/bin/bash
# From a clean root with stock WebGPU served on port 5379. Use a dedicated checkout.
set -euo pipefail
: "${COAX_FIXTURE:?export the private coax fixture path}"
export OUT="$(mktemp -d)" CARGO_TARGET_DIR="$PWD/target"
echo "Private measurements in $OUT"
cp -R src-ui/wasm/webgpu "$OUT/stock"
trap 'cp -R "$OUT/stock/" src-ui/wasm/webgpu/' EXIT
build_probe() {
    local app="$OUT/app"
    if [[ ! -d "$app" ]]; then
        mkdir "$app"
        git archive HEAD | tar -xf - -C "$app"
        mv "$app/assets" "$app/empty-assets"
        ln -s "$PWD/assets" "$app/assets"
    else
        git archive HEAD src benchmarks/render/coax3d | tar -xf - -C "$app"
    fi
    python3 benchmarks/render/frame/split.py "$app" "$@"
    (cd "$app" && RUSTFLAGS="-Ctarget-feature=+simd128" cargo build --offline --profile wasm-bench \
        --no-default-features --features webgpu,coax-probe --target wasm32-unknown-unknown)
    wasm-bindgen --out-dir "$OUT/bind" --web "$CARGO_TARGET_DIR/wasm32-unknown-unknown/wasm-bench/ironfell.wasm"
    cp -R "$OUT/bind/" src-ui/wasm/webgpu/
    sleep 1
}
capture() {
    MODE="$1" ORDER="$2" MS="${3:-1900}" bun .claude/skills/run-iron/split.mjs
}
build_probe
capture material full,reuse,freezeColor,freezeColor,reuse,full,full,reuse,freezeColor,freezeColor,reuse,full
capture queue none,single,separate,submit,passes,passes,submit,separate,single,none,separate,passes,none,submit,single,single,submit,none,passes,separate 1700
export POSES=1
capture split normal,partition,split,split,partition,normal,normal,partition,split
capture normal split,partition,normal,normal,partition,split,split,partition,normal
capture one normal,normal,one,one,one,one
capture learn normal,normal,learn,learn,learn,learn
build_probe --fused
capture fused normal,split,split,normal,normal,split,normal,split
capture control split,normal,normal,split,split,normal,split,normal
SLEEPING=1 capture stillBase normal 1150
SLEEPING=1 capture stillSplit split 1150
build_probe --fused --wake
capture awake normal,split,split,normal,normal,split,normal,split
SLEEPING=1 capture wake split 1150
python3 benchmarks/render/frame/check_split.py "$OUT" "$OUT/split-results.json"
