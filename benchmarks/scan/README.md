# Scan

Finds places that look through everything because one thing changed. A handle is dragged on a page of many shapes, so one thing moves, and every line that ran is counted. The same on a page ten times larger: **a line that ran more often there is a scan.**

```sh
benchmarks/scan/run.sh              # every page
benchmarks/scan/run.sh solids joins # some
```

`SCAN_ACT=hover` passes the mouse over the shapes instead. `edit`, `add` and `undo` change a node of the page's own: use them with `nodes`.

About 20 s once built, over a minute the first time. It needs macOS, Chrome and the command line tools. Builds stay in `/tmp/iron-scan` (`IRON_SCAN` moves them), with the results of each act in a folder of its own. **It fails when something new grows, or more than `allowed.json` says.** What is there is owed, not blessed: after a step that lowers it, `run.sh --allow` writes down what is left. Look at the difference before committing it.

The pages are made in the app, once, those that are missing: with a server running, `BASE=http://localhost:5185/Ironfell/ bun benchmarks/scan/pages.mjs /tmp/iron-scan/pages`. Remake them after a change of format.

| File | What it says |
|---|---|
| `<page>.rust.txt` | Rust lines that ran more often on the larger page, by function: runs a step on each |
| `<page>.js.txt` | The same for the programs' side, in Chrome |
| `SCAN` in the output | A step's time and instructions on the engine's thread, without the card. Native, on a build that counts nothing. `bars` changes every shape: the difference of its pages over 108 is what one rectangle costs there |

Two more, by hand: `most.py <dir> <page-size>` lists the busiest lines whatever the size, which shows a change widened to a fixed number of things. `sampled.py <file>` reads what macOS `sample` saw.

**It counts our own lines only.** A search inside Rust's library, such as `list.contains(x)`, counts once however long the list. The time shows those: if a page's time grows more than its lines explain, sample it. `settle_repeats` was found that way.

`engine/scan_test.rs` is the test it runs. It is built only by `run.sh`.
