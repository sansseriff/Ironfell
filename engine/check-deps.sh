#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
for target in wasm32-unknown-unknown "$(rustc -vV | sed -n 's/^host: //p')"; do
  tree=$(cargo tree --locked -p iron_engine --target "$target" -e normal,build --prefix none)
  if grep -E '^(bevy|vello)(_| )' <<<"$tree"; then
    echo 'The active engine must be independent of Bevy and Vello.' >&2
    exit 1
  fi
done
