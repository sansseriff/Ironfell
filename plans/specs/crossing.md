# One graph across the thread (`OG-13`)

**What it is for.** A program (`code:js`) runs in a worker; the document and its graph are in Rust. Three rounds of council reviews of PR #59 reproduced some 45 faults. The graph, undo and the drawing settled. The edge between the document and the worker did not: it had 14, 13 and 9 faults, each another mix of the same events (a program fails, sleeps, is replaced, the worker is restarted, an action comes late). This plan replaces that edge.

**Status:** the second design, 26 December 2026, after a council on the first (§11). Built of it: a random test that holds actions and state to exactly what they should be, the reader that refuses damaged packets, and a first form of the success rule.

## 1. What is wrong with it

Two halves decide the same things. The document decides what to ask, in what order, and what an answer is worth. The worker decides again: whose turn it is, what counts, what others may read of it, what an action has changed. Each keeps marks about the other (some ten for each program in `query.rs`, three sets in `live_runner.ts`, two in `live_models.ts`). After an unusual event two of them disagree.

And at the edge the graph stops being one. A program's inputs are one record in one cell. When a field changes, the record is made anew and `Queries::tell` compares each field with a copy of what was sent.

The first design made the edges signals and left both halves in charge. The council found the faults that leaves. So:

## 2. The design

> **A program is a cell of the document's graph, like a formula or a layout. The only thing that is different is that working it out takes a crossing. The graph alone says when it runs. The worker keeps what is expensive to move (its state, its values, its shapes) and decides nothing.**

1. **It has a height, as every cell has.** The pass runs what is marked from the lowest height up. A program stands at the end of its *stage*, above every formula and layout that waits for no more programs than it does, and what reads it begins the next stage. So at the end of a stage all of its marked programs are handed out as one batch; the pass stops, and goes on from there with the answer. So a program runs after everything it reads, whatever is in between (another program, a formula, a layout), and never on a mix of old and new. This is the graph's own order (`graph.rs`), which has had random tests since `EN-8`. `programs_after`, `hold`, `back`, `stir`, `wake` and `outdate` go, and with them the worker's `arrange`, ranks, rounds and `later`.
2. **Each input is a cell** (`NativeKey::Port(program, slot)`), worked out from its own part of `record(…)`. The record itself is worked out only if something reads it whole. The size a program is given is a port apart from the theme's colours, so a resize does not send those. **Nothing is ticked off as sent.** A port has the number of the batch it last changed before, a scope (§5) the number of the batch it was last handed. What is newer goes along. A new scope was handed nothing, so everything is newer.
3. **Each output is a cell too, with its own readers and its own failure.** What the program is told about an output is what its readers need: nothing (nobody reads it, so it is not worked out), *say when it changes* (only programs read it), or *send it* (something in Rust does: a formula, the inspector, an agent that asked; that one is a reader until it has its answer). What is wanted has a number as a port has. An output that fails is that output's failure: what reads it fails as it would at a formula, the picture and the others are good. So looking at a broken output changes nothing else.
4. **A value may stay in the worker, and the document holds a handle to it:** which program, which output, which version. A port whose formula is just another program's output, with or without a literal default, holds the handle. It is an ordinary value of an ordinary cell: bound to another program, or the other program having run again, it is another handle, so the port is marked, also when the number behind it is the same. There is no list of links beside the graph.
5. **A formula makes a handle only once that output has been given.** Until then (`query.initial`, a program that never ran or never went well, an output it does not have) Rust works the formula out as any other, default and all. And what a handle stands for went through the same door as what is sent (§6). So a link cannot mean something else than its formula.
6. **A port that fails** (its formula does) stops its program, as an input that fails does today: no turn, its picture stands, and it says which input and why.

**Circles.** Programs that read each other are an error in the graph's own words ("a cycle"), as formulas that read each other are. Going round eight times goes. One circle is right and stays: a program says its size, layout places it, and it is told its box. So a size does not raise a height: it arrives as a change from outside, as a person's drag does, and starts a second pass, at most twice for each edit (`keep`, as now).

**What it costs.** One crossing for each stage, instead of one for a chain of links. A crossing was measured at 5 to 15 µs, with the machine busy. Of the demo's 43 programs 14 read no other, 21 stand in a chain of two, 4 in one of three and 4 in one of four. So a page there needs up to four crossings, some 60 µs of a frame's 8 ms. Measured again in step 1, before anything is taken out.

## 3. When it counts

Two rules, both kept in the worker, inside the turn:

- **A picture counts when nothing in it failed:** what it draws, and its size. Else the last picture and all outputs stand, and the program says why.
- **A step (an action, a `ui.tick`) that throws, or whose write the document refuses, did not happen.** The state is put back as it was: each setter's value. What a program changes inside an array of its own is its own affair, as in any signals library.

A step that went well stands also when the picture fails after it, as an edit of a param does. Else a program that cannot draw one state could never leave it.

**The document takes back nothing.** An answer counts when it comes, unless its scope is gone. A shape whose path Rust cannot read is that shape's fault and is said beside it: the shape stays as it was, the rest of the picture and the outputs are good (as now).

Nobody has to wait for that decision, because nobody has run on it: a program that reads another is handed out after the other's answer is in. That is what the worker's own order could not give.

## 4. An action

An action marks its program, so it waits until everything the program reads is up to date, and goes with the batch. Then two halves, as in Rust, where an edit is written first and worked out after:

1. **The program says what to write.** Nothing is drawn or given yet.
2. **The document writes it, or does not,** and hands the program out again with what its inputs are now. Not written: its state is put back, and it says so. An action that writes nothing is one turn.

So the worker never holds a value the document has not: also not when the document limits what is written (a slider that ends at 4), which today leaves the program at 7. One action of a program at a time: the second click of two sees what the first wrote. An action is needed work, so its program has its turn also while its page is hidden. It leaves the queue when it is answered, not when it is sent; if the worker is lost before that, nothing of it has happened, and it goes again (not the one to blame).

**When it is not written.** Every edit has a number, an action the number of the moment it was called, and what it writes counts as done at that moment. While an action waits, the document notes which leaves were edited, and by what number. The action writes through the bindings as they are; if a leaf on the way (the input, a binding between, the value itself) was edited *after it was called*, that edit stands and the action does nothing. Two clicks: the first one's edit is older than the second click, so both count. An edit in between and its undo are both later: the action does nothing. No values are compared, so equal ones cannot fool it.

A stroke (`move … end`) shows what it sets in its own program only, as now. That stays until the document's next word, which `end` always brings.

## 5. A program's life in the worker

It is owned by a scope with a number that is never used again. All that is said to it or by it carries the number, and what comes from a scope that is gone is dropped.

- **Made** when it is to run and has none: with its source and all its ports. That is the only way one is made, also after the worker was lost.
- **Hidden:** it has no turns. The graph does that already for whatever nobody sees: its ports stay marked. State and buffers stay where they are. What a shown program reads is needed, so it is worked out though its page is hidden, through any number of steps, as for a formula. *It is never put away to save memory;* that can come when a document needs it.
- **Its source changed, or which inputs it has:** a new scope. (An input that reads something else, a program or a param, is only a port that changed.) The old one has no more turns, and goes when the new one has had a good one. Until then what reads it reads the old one's outputs, as its picture is the old one's. The making failed: that scope is gone, and the next change makes another.
- **The worker is lost** (it crashed or a program did not end): all scopes are. All programs are to be made, in the order of their heights. A handle to what is lost is a fault of the port ("what it reads has no answer") until its program has run.
- **Who is to blame** is not made again until its source or a port changes; another handle is a change too. Its action, if it had one, is refused. In shared memory the worker writes whose function runs, as now. Without it: the programs of the lost batch are handed out one at a time, and the one that is alone when the worker is lost again is it.

**Time** is an event of a frame. A program with a clock gets the time since its last, if it is shown and up to date; `ui.tick` caps a step at 0.1 s as now, so time it slept through is not made up. A step that fails is put back, and the clock stands until something else changes. If only the picture fails, time goes on.

## 6. A batch

One is out at a time. What changes meanwhile is marked, and goes in the next.

```
to the worker   { run, drop: [scope…], turns: [{ scope, source?, ports: [slot, value | handle…],
                  wants: [output, no | tell | send…], action? | refused? , dt? }…] }
back            { run, turns: [{ scope, set | failed: why |
                  shapes changed, outputs changed: [output, value?…], size?: none | [w, h], clock: on | off }…] }
```

| Each delta | is against |
|---|---|
| ports, wants | the batch this scope was last handed (§2.2); a new scope: none, so all |
| shapes, outputs, size | what this scope last had counted; a new scope: nothing, and the picture is replaced whole. A turn that failed adds its changes to the next. |

- **Late.** The frame waits for a batch as long as now (8 ms). Past that it is shown with what there is, and says `pending`. When the answer comes, the pass goes on *upwards from there first*: what reads the late one has its turn before anything lower begins again, a clock's next step also. So a program that is always late, or dragged all the time, does not starve what reads it. That is the one case in which a program may run on a mix: the late answer, and other inputs that are newer. It is marked `stale` and runs again.
- **A packet Rust cannot read** is a fault of our own code: the worker is taken as lost, since it counts what it sent as told, and the program is to blame. The reader checks a turn wholly before it changes anything, and has no `expect`.

**What the document keeps for a program:** its scope (and the old one, while there is a new one); its picture; its waiting actions; whether its clock runs, and since when; why it failed. Which ports are marked, and whether it is to run, the graph knows. Whether it is out, the batch says.

**What stays of today's rules,** by name: `initial` (§2.5); a size settles within two pixels and two passes (`keep`); `debounce`, which marks the program only when its ports have rested; the numbers that `settled` waits by, now the batch a scope was handed and the batch it answered; `pending` for whoever asks is "to run or out, and needed", so a hidden program with changed ports is not pending and the editor can rest.

**Values** have one door: whatever a program says goes through `data()` where it is said, inside its turn, with the reader's own limits. Past it, packing cannot fail. Requests stay JSON in this change: turning them into bytes is another matter, and changes no rule.

## 7. How it is known to work

**A second way of working it out, to compare with.** The test's programs come from a small family (sums, counters, state that begins again with an input, switches that fail, sizes, clocks, actions). For each, the test has the same thing in ten lines of Rust. A **reference** goes through the same steps one after the other: no worker, no lateness, no sleep, everything worked out anew after each step. At rest the document must equal it: each value, picture, state, reason and undo step, and each action either done or refused as there. That catches what is lost, which today's test does not: it accepts an action that did nothing and a state that began again.

- **Steps at random:** params, sources, bindings (direct, with a default, through a formula, through layout, to another program with the same value), circles made and undone, pages shown and hidden, actions one after the other and with edits between, undo and redo, programs deleted and brought back, late answers, a worker lost at any moment, programs that never end, one-time reads.
- **In between,** at each frame: no program ran on a mix (each writes down the version of what it read), nothing hidden had a turn that nobody needed, nothing ran twice without a reason.
- **Values:** random ones, also strange, from a program to Rust and back. **Bytes:** random damage to good packets, and random packets, into the reader and what applies them. No panic, and the picture as before or a good one.
- **Done means:** the test finds each of the 36 faults when it is put back (as a patch, where one can be), and 20,000 runs of 40 steps find none, native and in Chrome. The pair no slower.

**If it finds another *kind* of fault once §2 is built, the design is wrong:** stop and say so.

## 8. Every event in every state

What the graph knows is in brackets. A cell says what happens to the program itself; what reads it follows by the graph.

| | No scope | At rest or to run | Out in a batch | Hidden | To blame, or its making failed |
|---|---|---|---|---|---|
| **A port changes** | [to run] | [to run] | noted by its number, runs again after the answer | noted; no turn until needed | made anew |
| **Source, or which inputs** | [to run] | new scope; the old one stands until the new one went well | same; the answer of the old scope still counts if it comes first | noted | made anew |
| **Bound to another program** | a port changes | a port changes | a port changes | a port changes | made anew |
| **Shown again** | made if it is to run | – | – | runs if anything is newer than its batch | – |
| **Hidden** | – | no more turns, unless something shown reads it | the answer counts | – | – |
| **Action** | made, then the action | its turn, when what it reads is up to date | next batch | its turn, also hidden | refused, with the reason |
| **Write refused or limited** | – | – | state put back; the ports say what is so | same | – |
| **Frame of a clock** | – | a step, if it is shown, up to date and nothing above waits for its last | nothing; the time adds up to 0.1 s | nothing | nothing |
| **A step throws** | – | – | put back; the clock stands until a change | same | – |
| **The picture fails** | – | – | last picture and outputs stand; the state and the clock go on | same | – |
| **Making it fails** | – | – | scope gone; the old one stands | same | – |
| **Worker lost** | – | scope gone, [to run] | same; its action goes again | scope gone; made when needed | stays to blame |
| **Deleted** | – | scope dropped, actions refused | the answer is dropped | same | forgotten |
| **Undo of that** | made as new: state begins again | | | | |
| **An output is read, or no longer** | [to run] | noted by its number; reading makes it run | noted | reading makes it needed | – |
| **Late** | – | – | §6 | – | – |

This table is the specification. Each row and column is a kind the random test can choose, and it counts how often each cell was tried.

## 9. What the council's sequences become

| Astra | |
|---|---|
| Rust refuses a producer's drawing after its follower ran on it | It refuses a shape, not a turn (§3). |
| A is replaced while a batch with A and B is out | They are never in one batch (§2.1). |
| Two clicks; an edit and its undo in between | The second sees what the first wrote; later edits stand (§4). |
| A refused write, no port changed | The worker never held it (§4). |
| A hidden producer; bound to another with the same value | Needed by what is shown (§5); another handle (§2.4). |
| B reads A directly and through a formula, with an action waiting | The action is B's own work, so its turn comes whatever the formula says. `size → layout → B` has a height, or is a second pass (§2). |
| A tick that throws · a circle · a hang without shared memory · a packet that says made and went | §3 and §5 · an error · one at a time · checked wholly first, and damaged packets are in the test. |

| Opus | |
|---|---|
| The document limits a write | §4. The test gets inputs with limits. |
| Bound from a param to a program; one more field | A port changes; a new scope (§5). |
| A replaced program that others follow | They go on reading the old scope, then get a new handle (§5). |
| A slow clock starves its reader | Upwards first (§6). |
| Two that read each other through formulas | An error that names them (§2). |
| A follower hangs on a linked value | Another handle is a change, so it is made again (§5). |
| Two actions in a frame · an action on a hidden page | §4 |
| One port's formula fails while another changes | No turn (§2.6). |
| An innocent program's action when the worker is lost | Goes again (§4). |
| A refused packet · half a clock step · a function through a link · looking at a broken output | §6 · §3 · one door (§6) · its own failure (§2.3) |

## 10. Size and steps

| | Now | After |
|---|---:|---:|
| `query.rs`, the half for programs, and `lib.rs`'s (`visit_queries`, `live_asks`, `take_live`, `follows` …) | about 900 | about 620, in `programs.rs` |
| `graph.rs`: `programs_after`; then ports, outputs, stages, stopping and going on | 55 | about 260 |
| `live_runner.ts`, `code_models.ts` | 240 | about 140 |
| `live_models.ts` | 248 | about 140 |
| `live.ts`: rest, going on, `given` | about 40 | about 30 |
| the hosts in `engine/` and `src-native/` | about 160 | about 130 |

Some 300 lines fewer if nothing is forgotten; the council's guess for the first design was level, and both guesses are guesses. The tests grow by about 500. **Stop and ask** if the code comes out longer than now.

1. **The test first,** against the code as it is: the table's events, inputs with limits, formulas that fail, hangs through a link. It must find what the councils found. Measure crossings on the demo's pages.
2. **Programs as cells:** ports, outputs, stages, handles, one batch out. The worker's order and all marks go in the same step.
3. **Scopes:** made in one way, hidden, replaced, lost, to blame.
4. **Actions and time.**
5. **The door for values.**

## 11. The council on the design

**First design,** 26 December: Astra 6/10, Opus 6/10. Both: the text took away marks that were the only record of a rule, and did not write the rules down (now §8); two parts of the program decided the order; outputs were one record; the test could not see a lost action.

Taken: Rust as the only order and an edge for each output (Astra), numbers in place of marks, the table, looking kept apart from failing, a refused packet as a lost worker (Opus), no putting away, no bytes towards the worker.

Not taken:
- *Rust must be able to refuse a turn after it was good* (Astra). It need not (§3), and then nobody has to be told to take anything back.
- *Rust sends the worker the order and the worker keeps to it* (Opus). That saves crossings, but then a program again runs on what the document has not taken in. A crossing costs a few µs.

## 12. What may be wrong with it

- **A step in the chain is a crossing.** Good for 4 steps. A document with 40 in a row would pay 0.6 ms.
- **One slow program holds up all of the next stage,** also what does not read it. It did already: there is one worker.
- **A hidden program keeps its memory.**
- **An action takes two crossings.**
- **Whole values.** A list of 10,000 numbers that changes in one place crosses whole when Rust reads it. Not addressed.
