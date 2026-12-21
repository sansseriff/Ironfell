#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
tree=$(cargo tree --locked -p iron_engine --target wasm32-unknown-unknown -e normal,build --prefix none)
if grep -E '^(bevy|vello)(_| )' <<<"$tree"; then
  echo 'The active engine must be independent of Bevy and Vello.' >&2
  exit 1
fi
