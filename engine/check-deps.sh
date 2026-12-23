#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
check_shipped() {
  local tree
  tree=$(cargo tree --locked -p "$1" --target "$2" -e normal,build --prefix none)
  if grep -E '^(bevy|vello)(_| )' <<<"$tree"; then
    echo "$1 on $2 must be independent of Bevy and Vello." >&2
    exit 1
  fi
}
check_shipped iron_engine wasm32-unknown-unknown
check_shipped iron_engine "$(rustc -vV | sed -n 's/^host: //p')"
check_shipped iron-native aarch64-apple-darwin
