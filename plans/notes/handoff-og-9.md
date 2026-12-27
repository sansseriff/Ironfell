# Starting `OG-9` to `OG-11a`

**25 December 2026.** The user approved building [`one-graph.md`](../specs/one-graph.md) §6, "The two ends of the graph", up to `OG-11a`, and then, the same day, **all of it**, with the tiny engine (`benchmarks/pair/straight.ts`) as its north star: performance on a par with plain JavaScript and HTML, or better. Show them the rectangle's price, part by part, and go on. Branch `t3/one-graph`, no PR yet. The plan holds the design, the limits and the open defects. This holds what the plan does not say.

## Order

1. **`OG-9`.** Start from where the instructions go, since the matched pair says Iron does two to three times a plain page's work. By samples, half of the engine's thread takes in what programs changed (the table in §6); instructions by stage are still to be counted. Then the counters and the tests that may only fall.
2. **`OG-10`,** one repair at a time, each with its count before and after.
3. **`OG-10b`:** the settling loop. `bounce.mjs` and `diamond.mjs` in `.agents/bench/plain/` show the faults (git-ignored: make them tests).
4. **`OG-11a`:** the survey first, then a rectangle the whole way, on the item's table that later steps use (council round 3). Stop. Show the user the counts, the pair, the lines and what was not built. A changed rectangle should cost at most 60,000 instructions (290,000 now, 6,000 at the least).

After each step: the pair (`benchmarks/pair`), the counts, and what of its row was not built, said plainly.

## What the user cares about

- No scanning for changes, and no asking by name for what is known. They have asked for this several times and been told it was done when it was not.
- The same program on both sides of any comparison. Instructions, not milliseconds.
- 20% of a plain page is the goal, and it is reachable: `benchmarks/pair/straight.ts` does the 2D page in half a plain page's instructions with Iron's threads and overrides. Build up from it. Do not propose a softer goal from what today's stages would save. No forecast without a measurement.
- They asked whether this is whack-a-mole. Say so if it starts to be.
- Plain language, and why a thing was left out, not only that it was.

## Where things are

- **Finding what changed, today:** `src-ui/model/live.ts` `item` (one watcher for a whole shape, `normaliseScene`, then every field compared) → `pack.ts` → `query/live.rs` `Picture::apply` (merged into a record) → `lib.rs` `settle_repeats` (the list walked, `leaves.contains`, `omitted.contains`, `settle_presence`) → `graph.rs` `touch_from` and `same_to` (every reader visited) → `drain` (cell numbers dropped) → `engine/panels.rs` `Page::update` (leaves become nodes) → `projection.rs` `Paint::get` (properties read by text) → `Painter::patch` or a whole rebuild.
- **Temporary counters** that gave the table of 25 December: `.agents/bench/plain/tally.patch` with `tally.mjs` (git-ignored, on this machine only). They take a lock and make strings: use the places, not the code. `work.rs` is where the kept ones go.
- **Stage times:** `.agents/bench/plain/embed.mjs`. **What is in the tick:** `tickkids.mjs`. **By function:** `inside.mjs`.
- **Scans nobody suspected:** `benchmarks/scan/run.sh`, about 20 s once built. Run it after each step: its large pages should come down to its small ones.
- `graph_ms` holds the wait for programs: take off `model_collect_ms`.

## Easily got wrong

- Build: `bun run wasm` (about 30 s). Rust tests need `--target aarch64-apple-darwin`. Vite: `nohup bunx --bun vite --port 5385 --strictPort`, and stop it after.
- There is no `node` on the path: use `bun`.
- Timing and instruction runs run alone. Counts can run side by side.
- `LIVE_MODELS` is ASCII only. After a prompt edit: `bun run discovery`.
- The differential suite was last run in full before `OG-5`'s fix to outputs and status. Run it before changing the graph, to have a clean start.
- Not run since `OG-5`: the native build and its drag test, `soak.mjs`, the retained text, plot, edges and images scripts.
