#!/bin/zsh
# Which lines run more often on a larger page, for the same one change. SCAN_ACT=hover|edit|add|undo run.sh [page ...]; IRON_SCAN keeps the builds and results.
set -e
here=${0:A:h}; root=${here:h:h}; out=${IRON_SCAN:-/tmp/iron-scan}; act=${SCAN_ACT:-drag}; res=$out/$act; mkdir -p $out/pages $res; cd $root
typeset -A sizes; sizes=(shapes "100 1000" texts "100 1000" nodes "100 1000" solids "100 1000" joins "100 1000" programs "10 100" inputs "10 100" outputs "10 100" boards "10 100")
kinds=(${@:-${(k)sizes}})
[[ -f $out/pages/index.json ]] || # needs a server: see the README
  bun $here/pages.mjs $out/pages
build() { # count | time
  printf '#!/bin/sh\nexec "$@" --cfg iron_scan --check-cfg "cfg(iron_count)" %s\n' "$([[ $1 = count ]] && echo '-C instrument-coverage --cfg iron_count')" > $out/$1.new
  cmp -s $out/$1.new $out/$1.sh || mv $out/$1.new $out/$1.sh; chmod +x $out/$1.sh
  LLVM_PROFILE_FILE=$out/build-%m.profraw CARGO_TARGET_DIR=$out/$1 CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false RUSTC_WORKSPACE_WRAPPER=$out/$1.sh \
    cargo test -p iron_engine --lib --target aarch64-apple-darwin --no-run --message-format json 2> $out/$1.log | grep -o '"executable":"[^"]*iron_engine[^"]*"' | cut -d'"' -f4 > $out/$1.bin || { cat $out/$1.log; return 1; }
}
step() { # build, page-size, steps, asks log
  LLVM_PROFILE_FILE=$res/$2.profraw SCAN_LOG=$4 SCAN_STEPS=$3 SCAN_DOC=$out/pages/$2.json SCAN_MODELS=$here/models.ts SCAN_SLIDER='#4' "$(<$out/$1.bin)" --ignored --exact panels::scan_test::one_change --nocapture > $res/$2.$1.txt 2>&1 || { tail -5 $res/$2.$1.txt; return 1; }
}
build count & build time & wait
rm -f $res/*.asks(N)
llvm=/Library/Developer/CommandLineTools/usr/bin
for k in $kinds; do for n in ${=sizes[$k]}; do
  (step count $k-$n 10 $res/$k-$n.asks && $llvm/llvm-profdata merge -sparse $res/$k-$n.profraw -o $res/$k-$n.profdata && $llvm/llvm-cov export -format=text -instr-profile=$res/$k-$n.profdata "$(<$out/count.bin)" 2>/dev/null > $res/$k-$n.cov.json) &
done; done; wait
for k in $kinds; do (python3 $here/compare.py $res $k ${=sizes[$k]} > $res/$k.rust.txt; [[ $act != drag || $k = nodes || $k = boards ]] || bun $here/js.mjs $res $k ${=sizes[$k]} > $res/$k.js.txt) & done; wait
# Time alone, one page at a time.
for k in $kinds; do for n in ${=sizes[$k]}; do step time $k-$n 200; echo "$k-$n $(grep SCAN $res/$k-$n.time.txt)"; done; done
echo "Lines: $res/<page>.rust.txt and .js.txt"
