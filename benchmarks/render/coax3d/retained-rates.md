# Why fewer instructions barely changed CPU time

20 December 2026 · iron_engine WebGPU · live Coax, Chrome 158.0.8127.37,
M5 Mac, Metal, 1680 × 1000 at 1×. Both A/B (39fb63b7) and C (36baae72)
use the retained editor with neither Bevy nor Vello. This measures Chrome
CPU per viewer redraw, including the GPU process. It excludes device
execution time and does not measure input latency or display scanout.

## Reconcile the original numbers

[Original measurements](retained-editor-c.jsonl) include cycles. Take
equal-weight means of the six active windows for each build and divide
those means to preserve the identity below. The earlier report used medians.

    CPU ms = million instructions ÷ instructions per cycle ÷ million cycles per CPU ms

| Original iron_engine build | M instructions | M cycles | Instructions/cycle | M cycles/CPU ms | Chrome CPU ms |
|---|---:|---:|---:|---:|---:|
| A/B | 55.40 | 19.81 | 2.80 | 3.13 | 6.34 |
| C | 13.49 | 8.78 | 1.54 | 1.42 | 6.19 |

C retired 76% fewer instructions. It needed 56% fewer cycles. Those
cycles ran at 45% of the earlier effective rate, almost canceling the
time saving. In the GPU process alone, 5.20 M cycles became 4.19 M,
while 3.16 M cycles/ms became 1.53 M. This explains why GPU process CPU
rose from 1.65 to 2.75 ms. There is no evidence of a corresponding
increase in GPU process instructions. The original data lacks core residency.

## Change CPU conditions while keeping the scene and build fixed

[All 24 windows](retained-rates.jsonl) · [analysis](rates.py).
macOS proc_pid_rusage V6 reports total and performance-core CPU time,
cycles and instructions at the same endpoint. Convert Mach time using
mach_timebase_info. Sum across identical Chrome PIDs, including kernel
time. Cross-check against CDP. Performance share means the fraction of
CPU time charged to performance cores. Effective rate is a process-wide
average, not a direct reading of a hardware frequency register.

One unrelated arithmetic loop outside Chrome changes the scheduler and
frequency conditions. It does no graphics work. Start or stop that loop
within each launch, settle for 1.2 seconds, sample twice for 1.8 seconds
and reverse order across launches. Coax stayed near 60 viewer draws/s
and C reported four object patches, 640 forward bytes and one presentation
per draw in every window. No CPU affinity was forced.

| iron_engine · median per draw | Windows | P share | M cycles/ms | M instructions | CPU ms | GPU process CPU ms |
|---|---:|---:|---:|---:|---:|---:|
| A/B ordinary | 6 | 99% | 3.11 | 55.14 | 6.58 | 1.63 |
| C ordinary | 5 | 10% | 2.27 | 13.47 | 4.95 | 2.34 |
| A/B external load | 6 | 99% | 4.27 | 55.15 | 4.44 | 1.09 |
| C external load | 6 | 99% | 4.20 | 13.65 | 1.93 | 0.86 |

The first C window took 1.91 seconds and CDP and macOS differed by
4.6% because the endpoints were sampled separately. Exclude discrepancies
above 2% in analysis, a post-run choice. All others agree within 0.9%.
Including that window shifts ordinary C to 5.12 ms. The final two launches
pre-warmed the counter helper. Repeated windows share a browser and are
not independent trials.

Ordinary CPU ranges overlap (5.66–7.10 and 3.75–6.57 ms). At similar
high performance-core residency and rates they separate (4.11–4.59 and
1.85–2.01 ms). The GPU process reversal also disappears. The external
loop consumes roughly one additional CPU core excluded from Chrome totals.
It is a diagnostic perturbation, never an optimization. It changes several
variables together. We cannot infer Apple's scheduling rule, energy use,
or a guaranteed 56% saving on an otherwise idle laptop.

Even on performance cores, renderer IPC drops from 3.20 to 1.43. The
remaining operations retire fewer instructions per cycle. The counters
do not identify which stalls or instruction mix cause that. This is why
a fixed conversion from instructions to CPU time is unreliable even under
similar clocks. Next measure deadline misses and CPU under ordinary load
at actual high refresh, keeping per-process cycles, core shares and IPC.
For additional optimization, sample renderer and GPU process stacks in
separate diagnostic runs before changing presentation.

## Reproduce

Run the normal Vite editor for each revision with its matching WASM and
browser_runtime.ts. For this test both servers used the same C shell and
one substituted A/B's original generated module, binary and worker runtime.
Use the current driver and the private Coax fixture. Set BASE to the
corresponding server for each invocation. From the repository root:

```sh
cc -O2 benchmarks/render/coax3d/standalone/counters.c -o /tmp/coax-counter
export COUNTERS=/tmp/coax-counter
# Export COAX_FIXTURE and BASE before each run.
RATES=01 bun .claude/skills/run-iron/retained-cost.mjs
python3 benchmarks/render/coax3d/rates.py
```

Run order C 01, A/B 10, A/B 10, C 01, A/B 01, C 10. Each invocation
prints four JSON lines, in order. 0 means ordinary and 1 starts the
bounded external load. The Python script reads the two archived datasets.
