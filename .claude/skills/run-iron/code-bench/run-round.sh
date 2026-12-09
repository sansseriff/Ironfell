#!/bin/zsh
# Runs a red-team round: each task in turn, both arms, into .agents/bench/<round>/<task>/
# (plans/bitter-lesson/README.md, "Method"). Re-running continues each task from its
# state file, so an interrupted round resumes where it stopped.
#   zsh .claude/skills/run-iron/code-bench/run-round.sh round-1 [task1 task2 task3 task4]
# Needs Vite on :5173 (run-iron skill). Model and effort: MODEL, EFFORT (default Opus 5.5, high).
set -u
ROUND=$1; shift
if (( $# )); then TASKS=($@); else TASKS=(task1 task2 task3 task4 task5); fi
ROOT=${0:A:h:h:h:h:h}
cd $ROOT
for t in $TASKS; do
  out=.agents/bench/$ROUND/$t
  if [[ -f $out/comparison.md ]]; then echo "== $t already complete"; continue; fi
  echo "== $t ($(date +%H:%M:%S))"
  pkill -f page-host.ts 2>/dev/null
  bun .claude/skills/run-iron/benchmark-code-model.ts --task $t --resume $out \
    --model ${MODEL:-claude-opus-5-5} --effort ${EFFORT:-high} || echo "!! $t exited $?"
done
echo "== round $ROUND done ($(date +%H:%M:%S))"
