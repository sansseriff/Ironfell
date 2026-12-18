#!/bin/zsh
# The native cryogenic coax drag baseline (plans/bitter-lesson/mission.md M2,
# "See what recomputed during a drag"). Uses a disposable fixture, runs the
# self-test driver (src-native/test/coax-drag.js) in the dev-opt native binary
# on an unsaved demo page, then summarises the dump.
#
#   zsh benchmarks/coax-drag/run.sh [out dir]        (default /tmp/coax-m2)
#
# Build first: `bun run native:ui` and
# `MACOSX_DEPLOYMENT_TARGET=14.0 cargo build -p iron-native --bin iron-native --profile dev-opt --target aarch64-apple-darwin`
# (or BIN=… for another build). COAX_CONFIG='{"conditions":["shown-paused"]}' picks conditions.
# Nothing is written to the app's saved scopes: the page is `?demo`, and the
# fixture is a read-only input.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=${1:-/tmp/coax-m2}
BIN=${BIN:-target/aarch64-apple-darwin/dev-opt/iron-native}
mkdir -p "$OUT"
FIXTURE=${COAX_FIXTURE:-.agents/bench/coax/fixture.json}
[[ -r "$FIXTURE" ]] || { echo "Set COAX_FIXTURE to the saved coax benchmark document"; exit 1; }
if ioreg -n Root -d1 | grep '"CGSSessionScreenIsLocked"=Yes' >/dev/null; then
  echo "Screen locked. Run with an unlocked display and keep the native window visible." >&2
  exit 1
fi
STAMP=$(date +%Y%m%d-%H%M%S)
DUMP="$OUT/dump-$STAMP.json"
IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_JS_POINTER=1 IRON_NATIVE_DRAG_TRACE=1 \
  IRON_NATIVE_COAX_FIXTURE="$FIXTURE" IRON_NATIVE_COAX_CONFIG="${COAX_CONFIG:-{\}}" \
  IRON_NATIVE_DRAG_TRACE_OUT="$DUMP" \
  python3 -I -c 'import subprocess, sys
try:
    sys.exit(subprocess.run([sys.argv[1]], timeout=180).returncode)
except subprocess.TimeoutExpired:
    sys.exit("coax run timed out after 180 s; keep the native window visible")' "$BIN" 2>&1 | tee "$OUT/run-$STAMP.log" | awk '/^IRON_NATIVE_TEST|panicked|EVAL_ERROR/ {print}'
[[ -f "$DUMP" ]] || { echo "no dump written ($DUMP)"; exit 1; }
bun benchmarks/coax-drag/analyze.ts "$DUMP" "$FIXTURE" --json "$OUT/summary-$STAMP.json" | tee "$OUT/summary-$STAMP.txt"
