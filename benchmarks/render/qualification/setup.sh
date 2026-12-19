#!/usr/bin/env bash
# From the repository root. Build independent CPU references in ignored storage.
set -eu
root="$PWD/.agents/render-tools"
mkdir -p "$root"
uv venv --allow-existing --python 3.12 "$root/env"
uv pip install --python "$root/env/bin/python" skia-python==144.1 numpy==2.5.5 pillow==13.0.0 meson==1.12.1 ninja==1.13.2
export PATH="$root/env/bin:$PATH"
if [ ! -d "$root/thorvg" ]; then
    git clone --depth 1 --branch v1.1.4 https://github.com/thorvg/thorvg.git "$root/thorvg"
fi
test "$(git -C "$root/thorvg" rev-parse HEAD)" = 47658a80842f3b3182aded036190edf459beabe7
meson setup "$root/build" "$root/thorvg" --buildtype=release -Dbindings=capi -Dloaders= -Dthreads=false -Dextra=
meson compile -C "$root/build"
cargo build --release --locked --target "$(rustc -vV | sed -n 's/^host: //p')" \
    -p iron-render-bench --features qualification --bin qualify
