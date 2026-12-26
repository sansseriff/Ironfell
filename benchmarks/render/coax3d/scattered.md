# Scattered publication in one ordered point batch

Apple M5, Bun 1.4.3, Iron 5d6481d4, [50 raw windows](scattered.jsonl). The
driver, `scattered.ts` in this folder, measured an answer format that
[OG-11](../../../plans/specs/one-graph.md) replaced, and went with it: it is in
git at 393c8fbd.

For 960 scattered changes in 100,000 points, indexed publication took
**91% less process CPU** in this isolated loop. At full movement it cost
42% more. Keep full snapshots for dense changes and recovery. The 50,000
case has overlapping CPU ranges, so these runs do not establish a precise
switch threshold.

| Changed slots | Full CPU µs | Indexed CPU µs | Full bytes | Indexed bytes |
|---:|---:|---:|---:|---:|
| 1 | 750.3 | 9.1 | 800,401 | 411 |
| 960 | 761.4 | 70.5 | 800,402 | 11,921 |
| 5,000 | 781.2 | 169.0 | 800,403 | 60,401 |
| 50,000 | 843.2 | 755.7 | 800,403 | 600,401 |
| 100,000 | 906.0 | 1,284.3 | 800,403 | 1,200,402 |

Each value is the median of five window means per tick. Each window warms
24 ticks and measures 160. Mode order alternates by round, sizes ascend.
CPU sums user and system time from process.cpuUsage, including runtime
threads. Raw elapsed times include scheduling. Bytes count one shared
buffer record including metadata. The shortest indexed windows varied
from 5 to 49 µs CPU per tick.

Both paths move X by 0.25 for the same rotating slice of a seeded
permutation, write and drain Iron's answer buffer once, then update two
independent preallocated XY arrays. Full uses Iron's normaliseScene on
every tick. Indexed reuses initial scene metadata, packs Float32 slot, X
and Y triples into the binary field and updates in place by original slot.
This experimental payload requires its own decoder. It rescans affected
32-point blocks for finite coordinates and extrema, then reduces all
3,125 boxes. The extrema and dirty flags occupy 53,125 bytes. There is a
fixed scan even for one edit. Above two thirds changed, triples alone
exceed full XY bytes.

Both readers matched fresh full coordinates in exact order and bounds at
the end of every window. Separate untimed assertions moved opposite
outliers inward, shrinking bounds from [-101,-201,901,801] to
[-1,-1,500,200]. Reader B skipped revision 1 and rejected the revision 2
patch based on 1 without mutation. It recovered from a full revision 2,
rejected late revision 1 and accepted revision 3 alongside A.

This assumes trusted unique dirty indices supplied by the model, fixed
length and style, integer diameter 2 and quarter-unit coordinates. It omits
dirty discovery, general scene validation and rounding, resets across model
lifetimes and switching modes within a stream. Readers run sequentially
in one process. No worker contention, Wasm conversion, layout, rendering
or GPU work is measured. Next test end-to-end delivery with a sleeping
panel, identity reset and layout invalidation on shrinking bounds before
drawing conclusions about editor CPU.
