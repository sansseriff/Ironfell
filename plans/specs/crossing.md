# One graph across the thread (`OG-13`)

**What it is for.** A program (`code:js`) runs in a worker; the document and its graph are in Rust. Three rounds of council reviews of PR #59 reproduced some 45 faults. The graph, undo and the drawing settled. The edge between the document and the worker did not: it had 14, 13 and 9 faults, each another mix of the same events (a program fails, sleeps, is replaced, the worker is restarted, an action comes late). This plan replaces that edge.

**Status:** a design, 26 December 2026. The success rule (§4) and the random test (§8) are built. The rest is not.

## 1. What is wrong with it

The rest of Iron is signals: a value knows who reads it, and a change goes to its readers and nowhere else. At the edge that stops.

- **Inputs are widened and then scanned.** A program's inputs are one record in one cell (`query.input`). When one field changes the record is made anew, and `Queries::tell` compares each field with a copy of what was last sent.
- **What was said is remembered in four places.** In `query.rs`, some ten marks for each program (`seen`, `asked`, `answers`, `pending`, `behind`, `told`, `data`, `unsent`, `look`, `setting`, `owed`, `held`, `rest`, `back`); in `live_runner.ts` what was told, is to be told, and is out; in `live_models.ts` what is at rest. Each mark was right for its case. After an unusual event two of them disagree.
- **Results counted before it was known that they would.**
- **Nothing tried the events in random order.** The drawing has such a test, and it settled in one round.

`one-graph.md` §3.3 said `set: [input, value…]`, and `OG-11d` wrote down that it was not built. This builds it.

## 2. The design

> **The worker holds the other half of one graph. An edge between the halves is an edge: it carries a change when there is one, while someone reads.**

1. **An input is an edge.** Each field of `record(a: …, u: …)` is a cell of its own (`NativeKey::Port(program, slot)`) that reads what that field reads. When its value changes it marks itself changed, as any cell does. A batch sends the ports that changed. There is no copy of what was sent and nothing is compared.
2. **An output is an edge the other way.** It crosses while something in the document reads it. Starting and ceasing to read is what is sent. An agent or the inspector that looks once is a reader until it has its answer: `Once`, `look`, `unsent` and the wait for quiet go.
3. **An output that another program reads stays in the worker.** A port whose formula is just `get(get(#m.query.value, 'data', …), 'name', literal)` is sent once, as a link, and never carries a value. Any other formula is Rust's, and its port an ordinary one.
4. **A program in the worker is owned by a scope** (as in Solid). A scope has a number, never used again, and everything said to or by the program carries it. It is made when the program is first wanted, with all its ports' values, and disposed when the program is deleted, its source changes, or the worker is lost. What comes from a disposed scope is dropped by its number. *Wanted and not made: make it* is the only rule, so a new worker is no case of its own.
5. **A program that is not shown sleeps: it is given no turns.** It is not taken apart. `awake` is one more edge. Its changed ports gather, and go when it wakes; state, links and buffers simply stay. Today it is put away with a copy of its state and inputs and built again to look as if it had not been: that goes. The price is memory; a scope that slept for long may be disposed, and its state goes, as when a tab is closed.
6. **Actions and time are events.** They happen in a batch, in order, once. Nothing of them is remembered but what §5 needs.

## 3. A batch

One is out at a time. While it is, changed edges stay marked. The next carries their values as they are then.

```
to the worker   { run, drop: [scope…], make: [{scope, node, source, ports, links}…], wait: [scope…],
                  set: [scope, slot, value…], awake: [scope, bool…], read: [scope, bool…], do: [{scope, seq, action | dt}…] }
back            { run, for each scope that had a turn: shapes, outputs, size, runs | failed: why, done: [{seq, set | failed}…],
                  waits: [scope…] }   or   { lost: why, by: scope… }
```

- Both ways as bytes in shared memory; where the page may not share memory, as messages. The native app carries the same bytes.
- **`waits`** says who still has something to do. The document asks the worker instead of guessing (`owed`, `back`, `stir`).
- **Lost:** every scope is disposed. The one to blame is not made again until its source or a port changes. Which one that is, the worker's shared words say (whose function runs), as now.

**What the document keeps for a program:** its scope's number, or none; which ports changed; its picture; whether its clock runs; why it failed. *Pending* is "a port changed, or it is in the batch that is out". Nothing else.

## 4. What counts

**A program's turn ends, and nothing in it failed: then what it works out counts.** The worker gives programs their turns after those they read. What reads it sees what it has `given`, never what it is working out. So a failed step, stroke or drawing is seen by nobody: not by followers' pictures, state, or actions. An output that is read and fails is a failure of the program. Built (`live_models.ts`, `turn` and `give`), in place of `bad`, `good`, gates, waking marks and a second settling.

**Order across both halves.** The document lists who must wait (`wait`): programs that read, through a formula or layout, something of a program whose turn is still to come (`programs_after`). That there are two orders, the graph's heights and the worker's ranks, is the one thing kept double. The other choice, Rust giving each turn, would cross once for each program in a chain.

## 5. What an action writes

Called, an action keeps for each input **where a write to it would go**: the leaf and how the value is turned round, resolved then, and the leaf's value. Its answer writes only where both are still so. A scope disposed before it answered: the action is refused and says so.

## 6. Values

Ten of the faults were of packing and have nothing to do with the above. They get their own medicine:

- **One door.** Whatever a program says goes through `data()` where it is said, inside the program's turn, with the reader's own limits (depth, width, length). Past it, packing cannot fail. The reader refuses a packet, and never panics.
- **A test of the two together:** random values, also strange ones (empty names, line breaks, bigints, cycles, holes, 70,000 fields), from a program through the packer and the reader. Each arrives as it was, or its program fails alone.

## 7. What each fault becomes

| | Round 1 | Round 2 | Round 3 | |
|---|---|---|---|---|
| **Impossible: there is no mark to go wrong** (first failure, waking without a producer, old size, state across a rest, links that changed at the same value, outputs after a restart, a replaced program lost, an unread output still sent, an action before a frame) | A5, A9, A14, A15 | A2, A3, A8, O1, O3 | 3, 6, 7 | 12 |
| **Impossible: it does not count yet** (§4) | A10, A11 | A5, A9 | 1 | 5 |
| **Packing** (§6): one door and a random test | A16, O5, O6, O7 | A7, A10, O2 | 4, 5, 9 | 10 |
| **Where an action writes** (§5): one comparison, of what is resolved | A4 | A1 | 2 | 3 |
| **A link means what its formula means** (§2.3): only one form is a link, with its default | A8 | A11 | 8 | 3 |
| **Single faults,** fixed: a loop that is no program's, a pointer kept too long, state that begins the same | A6, A7 | A4 | | 3 |

So the edge as signals and the success rule rule out 17 of 36. The other 19 need §5, §6 and the tests.

## 8. How it is known to work

`src-native/src/programs_test.rs` runs the real store, engine tick, worker thread and JavaScript with random steps: params, sources, bindings (direct, with a default, through a formula), pages shown and hidden, actions, undo, answers that come late, programs that fail in their picture, outputs or beginning, or never end. When nothing moves any more it checks one statement: **a program shows what it works out from its inputs as they are now, or says why not and shows what it last did; what reads it has what it shows; its state stays until it has a reason to begin again.** A failure is cut down to the fewest steps.

- To add: a lost worker at any moment, programs that read each other in a circle, clocks, sizes that layout hands on, strange values (§6), deleting and undoing programs.
- **Done means** 20,000 runs of 40 steps without a fault, web and native, and the pair no slower. **If it finds another *kind* of fault after §2 is built, the design is wrong:** stop and say so.

## 9. What goes, and the size

| | Now | After |
|---|---:|---:|
| `query.rs`: the code half | about 650 | about 330, in a file of its own (`programs.rs`); requests to servers keep `query.rs` |
| `live_runner.ts` | 156 | about 70: one batch out, and who is to blame |
| `live_models.ts` | 248 | about 200 |
| `live.ts`: rest and beginning again | about 25 | 0 |
| `graph.rs`: ports | 0 | about 90 |

Some 380 lines fewer. **Stop and ask** if it comes out longer than now.

**In steps, each with the random test:** 1. ports as cells, `tell` reads the marks. 2. scopes and sleep; what was at rest goes. 3. one batch out, from the store; the runner's memory goes. 4. outputs by readers; `Once` goes. 5. actions, and the door for values.

## 10. What may be wrong with it

- **Sleep keeps memory.** A document with a hundred pages keeps each program that was once shown.
- **A long batch holds up the next.** A slow program delays news for others, as now. A second worker would need a second account, or programs split between workers by page.
- **Heights and ranks** are two orders of one graph.
- **A port for each input** costs a cell. Programs have 2 to 20 inputs; some examples pass theme colours as forty.
- **Whole values.** A list of 10,000 numbers that changes in one place crosses whole, both ways. Not addressed.
