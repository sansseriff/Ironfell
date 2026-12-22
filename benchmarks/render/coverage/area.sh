#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
cp area.rs "$d/"
{
  cat ../multiscale/tree.rs
  sed -n '/^fn sample(/,/^}/p' ../many/many.rs
  sed -n '/^pub fn point(/,/^}/p; /^pub fn edited(/,/^}/p' ../fragmentation/pack.rs
} > "$d/inputs.rs"
rustc --edition 2024 -O "$d/area.rs" -o "$d/area"
"$d/area"
