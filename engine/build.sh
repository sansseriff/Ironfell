#!/bin/bash
# Build the retained web engine. Usage: engine/build.sh [fast|small]
#   fast   quick to compile, full speed, large download (`bun run wasm`)
#   small  slow to compile, about the same speed, small download (`bun run wasm:small`)
# Each writes its own directory; Vite loads the one IRON_WASM names (vite.config.ts).
# Sizes and timings: engine/README.md, "Fast and small builds".
set -eu
cd "$(dirname "$0")/.."
mode=${1:-fast}
case "$mode" in
  fast) profile=wasm-bench out=src-ui/wasm/retained std=() ;;
  # Rebuilds std, so its panic strategy and size settings match the profile's.
  small) profile=wasm-small out=src-ui/wasm/retained-small
    std=(-Z build-std=core,alloc,panic_abort,std -Z build-std-features=optimize_for_size) ;;
  *) echo "unknown build '$mode' (expected fast or small)" >&2; exit 1 ;;
esac
bash engine/check-deps.sh
version=$(awk -F'"' '/^name = "wasm-bindgen"$/{getline; print $2}' Cargo.lock)
if [[ $(wasm-bindgen --version 2>/dev/null || true) != "wasm-bindgen $version" ]]; then
  cargo install -f wasm-bindgen-cli --version "$version"
fi
# ${std[@]+…}: macOS bash 3.2 treats an empty array as unset under `set -u`.
RUSTFLAGS="${RUSTFLAGS:-} -Ctarget-feature=+simd128" cargo build --locked -p iron_engine --profile "$profile" --target wasm32-unknown-unknown ${std[@]+"${std[@]}"}
wasm-bindgen --web --out-name ironfell --out-dir "$out" "target/wasm32-unknown-unknown/$profile/iron_engine.wasm"
echo "$mode build: $out/ironfell_bg.wasm, $(wc -c < "$out/ironfell_bg.wasm" | tr -d ' ') bytes"
