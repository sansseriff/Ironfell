#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
profile=${PROFILE:-wasm-bench}
bash engine/check-deps.sh
version=$(awk -F'"' '/^name = "wasm-bindgen"$/{getline; print $2}' Cargo.lock)
if [[ $(wasm-bindgen --version 2>/dev/null || true) != "wasm-bindgen $version" ]]; then
  cargo install -f wasm-bindgen-cli --version "$version"
fi
RUSTFLAGS="${RUSTFLAGS:-} -Ctarget-feature=+simd128" cargo build --locked -p iron_engine --profile "$profile" --target wasm32-unknown-unknown
wasm-bindgen --web --out-name ironfell --out-dir src-ui/wasm/retained "target/wasm32-unknown-unknown/$profile/iron_engine.wasm"
