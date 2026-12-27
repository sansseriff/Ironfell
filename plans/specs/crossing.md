# One graph across the thread (`OG-13`)

**What it is for.** A program (`code:js`) runs in a worker; the document and its graph are in Rust. Three rounds of council reviews of PR #59 reproduced some 45 faults. The graph, undo and the drawing settled. The edge between the document and the worker did not: it had 14, 13 and 9 faults, each another mix of the same events (a program fails, sleeps, is replaced, the worker is restarted, an action comes late). This plan replaces that edge.

**Status:** built 26 December 2026 on `t3/one-graph`, after three council rounds on the design (§11). What came out otherwise than written, and what it cost, is in §10.

## 1. What is wrong with it

Two halves decide the same things. The document decides what to ask, in what order, and what an answer is worth. The worker decides again: whose turn it is, what counts, what others may read of it, what an action has changed. Each keeps marks about the other (some ten for each program in `query.rs`, three sets in `live_runner.ts`, two in `live_models.ts`). After an unusual event two of them disagree.

And at the edge the graph stops being one. A program's inputs are one record in one cell. When a field changes, the record is made anew and `Queries::tell` compares each field with a copy of what was sent.

The first design made the edges signals and left both halves in charge. The second put Rust in charge, by halting its pass at each program. The council found what that breaks. So:

## 2. The design

> **A program is a cell of the document's graph, like a formula or a layout. The only thing that is different is that working it out takes a crossing. The graph alone says when it runs. The worker keeps what is expensive to move (its state, its values, its shapes) and decides nothing.**

1. **It is a native cell** (`NativeKey::Program`), as a layout or a solver is. It reads what its inputs read and owns its `query.*` outputs, also before it has given any. So heights, need, sleep and the finding of circles are the graph's own and need nothing new.
2. **Running it in the pass works out its inputs and notes that it has work.** Nothing is sent. Of `record(a: …, u: …)` it works out the fields whose leaves have moved since (each leaf has that stamp; the others say again what they read, so that no link is lost), and gives a field whose value is another the number of the next batch. The record as a whole is worked out only if something reads it whole. `_ui` is taken apart in the same way, so a resize does not send the theme's colours.
3. **When the graph is at rest, the document hands out programs that have work,** takes their answers in as changes of their outputs, lets the graph settle, and does it again until there is none. The pass itself stays as it is and never stops halfway. Which go first: each cell has a **stage** beside its height, the most programs that stand one behind another beneath it, kept in the same walk as heights. All of the lowest stage that has work go as one batch. So a program runs after everything it reads, whatever is in between (another program, a formula, a layout), once, and never on a mix of old and new. `programs_after`, `hold`, `back`, `stir`, `wake` and `outdate` go, and with them the worker's `arrange`, ranks, rounds and `later`. Formulas and layouts never wait for a program: they are worked out on what there is, so what is dragged by hand follows in its frame though some program is slow. (One between two programs may be worked out on the old answer and again on the new one, as today. Nobody sees the first.)
4. **Each output has its own readers and its own failure.** All stand in one leaf, `query.value`, so each has a mark there that `get` understands: here, *in the worker* (a handle), *failed* (with why). A formula that needs the value of a handle fails until it has come, which it asks for by reading it. The graph knows already which formula reads which field of `query.value` (`Formula::fields`). What the program is told is what those readers need: nothing (nobody reads it, so it is not worked out), *say when it changes* (only programs read it), or *send it* (something in Rust does: a formula, the inspector, an agent that asked; that one is a reader until it has its answer). An output that fails is that output's failure: what reads it fails as it would at a formula, the picture and the others are good. So looking at a broken output changes nothing else.
5. **A value may stay in the worker, and the document holds a handle to it:** which program, which output, and the how-manieth value of it. The worker says when an output has another value, and only that makes another handle: a clock whose output stays the same runs nobody. A field whose formula is just another program's output, with or without a literal default, holds the handle. Bound to another program, or the other program having given another value, it is another handle, so the field has changed, also when the number behind it is the same. There is no list of links beside the graph.
6. **A formula makes a handle only once that output has been given.** Until then (`query.initial`, a program that never ran or never went well, an output it does not have) Rust works the formula out as any other, default and all.
7. **A field that fails** (its formula does) stops its program, as an input that fails does today: no turn, its picture stands, and it says which input and why. An action waiting for it is refused with that reason.
8. An input that is not written as a `record(…)` is one field, and goes whole.

**Nothing is ticked off as sent.** A field has the number of the batch it first belongs to, a scope (§5) the number of the batch it was last handed. What is newer goes along. A new scope was handed nothing, so everything is newer.

**Every event has a number, and what follows from it carries it.** An edit, a call of an action, a frame of what the document plays (a timeline, a machine): each takes the next number. The loss of a worker is none: what is made again for it has the number of the batch that was lost. A program that gets work keeps the number of the *oldest* event it has not answered. When an answer is taken in, what the graph then works out, and the work that makes for others, has the number that answer was for. What an action writes has the number of its call. A clock's step has none. So at any moment the document can say whether all that follows from the events up to some number is done. Three rules below ask just that.

**Circles.** Programs that read each other are an error in the graph's own words ("a cycle"), as formulas that read each other are. Going round eight times goes. One circle is right and stays: what a program says is laid out, and it is told its box. It is cut where the box goes in: `_ui.size` is read *beneath* (`Lane::Beneath`): it makes no height and no circle, but it carries need and says when it is another. So a program on a hidden page whose box something shown depends on still has its layout. So a program and a text that shows its output can stand in one row, as today. A program is told its box after the fact: when it is another once the graph has settled, that is work for the program, with the same number. So in one change a program may run on its old box and then again on the new one. That is the price of the cut and is allowed. Where it never comes to rest (a program that writes a long text when it is wide, and a neighbour that takes what is left), it is told eight times for one number and then keeps the box it has, until another event. That count is the only end: twice, as first built, left a program under a chain of three with a box it no longer had, and a second count of the sizes a program *reports* is gone. A reported size within 2 px of the last is still the last. Only `_ui.size` is cut. A field that reads a box by a formula is a link like any other.

**What it costs.** One crossing for each stage that has work, instead of one for a chain of links. A crossing was measured at 5 to 15 µs, with the machine busy. Of the demo's 43 programs 14 read no other, 21 stand in a chain of two, 4 in one of three and 4 in one of four. So a page there needs up to four crossings, some 60 µs of a frame's 8 ms. A native chain of two answers in 0.2 ms today, its work included. In step 1 a whole stage is measured (pack, wait, take in, settle), before anything is taken out.

## 3. When it counts

Two rules, both kept in the worker, inside the turn:

- **A picture counts when nothing in it failed:** what it draws, and its size. Else the last picture and all outputs stand, and the program says why.
- **A step (an action, a `ui.tick`) that throws, or whose write the document refuses, did not happen.** The state is put back as it was: each setter's value. What a program changes inside an array of its own is its own affair, as in any signals library.

A step that went well stands also when the picture fails after it, as an edit of a param does. Else a program that cannot draw one state could never leave it.

**The document takes back nothing.** An answer counts when it comes, unless its scope is gone. A path Rust cannot read is the fault of that one property and is said beside it: the property stays as it was, the rest of the picture and the outputs are good (as now).

Nobody has to wait for that decision, because nobody has run on it: a program that reads another is handed out after the other's answer is in. That is what the worker's own order could not give.

## 4. An action

**One at a time, in the order they were called,** over all programs, each done before the next begins. So two that each add one to the same param add two. **It goes when all that follows from events before its call is done:** in every program that is needed, boxes and what earlier actions wrote too. What was edited after it does not hold it up, so a click lands also while something plays that is slower than the frame. It then sees all that was done before it, and perhaps more. (A program that waits for its fields to rest, `debounce`, holds nobody up.) A hidden page does not matter. Then two halves, as in Rust, where an edit is written first and worked out after:

1. **The program says what to write.** Nothing is drawn or given yet.
2. **The document writes it, or refuses,** and hands the program out again with what its inputs are now. Refused: its state is put back as it was before the first half, and it says so. With that decision the action is over. What it wrote may have broken an input of its own program, or an edit has: the second half then waits like any turn, the write stands, and an order to put the state back is carried out though the program has no turn. Limited (a slider that ends at 4) is written: the program is told 4. An action that writes nothing is one turn, and those of one program that follow each other share it: the worker takes them in order until one writes, and says how far it came. So a stroke that is faster than its program stays with the hand.

So the worker never holds a value the document has not. Today it does, and draws 7 with a slider at 4.

**It belongs to the program it was called of.** Its source is another than when it was called, waiting or out: refused. (One that was changed and changed back is the same program.) The program is deleted, cannot be made, is to blame, stands in a circle, or has an input that fails: refused, with the reason. That too is decided only when what came before it is done: an input may fail for a moment, while a formula has the new choice and the old answer. The worker was lost before the answer came: nothing of it has happened, and it goes again.

**When an edit came in between.** Every edit has a number, an action the number of the moment it was called, and what it writes counts as done at that moment. While an action waits, the document notes which leaves were edited, and by what number. The action writes through the bindings as they are; if a leaf on the way (the input, a binding between, the value itself) was edited *after it was called*, that edit stands and the action is refused. Two clicks: the first one's write is older than the second click, so both count. An edit in between and its undo are both later: refused. No values are compared, so equal ones cannot fool it.

A stroke (`move … end`) shows what it sets in its own program only, as now. That stays until the document's next word, which `end` always brings.

## 5. A program's life in the worker

It is owned by a scope with a number that is never used again. All that is said to it or by it carries the number, and what comes from a scope that is gone is dropped.

- **Made** when it is to run and has none: with its source and all its fields. That is the only way one is made, also after the worker was lost.
- **Hidden:** it has no turns. The graph does that already for whatever nobody sees: its cells rest. State and buffers stay where they are. What a shown program reads is needed, so it is worked out though its page is hidden, through any number of steps, as for a formula. *It is never put away to save memory;* that can come when a document needs it.
- **Deleted:** its scope goes when all that follows from the edit is done, and not at once. A repeat may count one less for a moment, on the old answer of a program that says how many: what is there again after it is the same program.
- **Its source changed, or which inputs it has:** a new scope, and its state begins again. (That is a loss for an input that is added: today its state is kept. An input that reads something else, a program or a param, is only a field that changed.) The old one goes when the answer it may still owe is in, and has no turn before that. What it gave stays in the worker under the program's name until the new one gives something, as its picture does in the document. A picture of the old one that was still on its way counts; an action of it does not (§4). The making failed: that scope is gone, and the next change makes another.
- **The worker is lost** (it crashed or a program did not end): all scopes are, and all that was only there: what handles stood for has no value any more, which is a failure of the field that holds one ("went with the worker"). All programs that are needed have work, with the number of the lost batch or their own if that is higher, in the order of their stages. One gives something again: what reads it has its field back. One cannot: what reads it says so, and keeps its picture.
- **Who is to blame** is not made again until its source or a field of it is another *by something later than the lost batch* (its number is higher). That may have come while the program hung: a hand that has dragged on from the bad value brings it back by itself. What it reads, made again after the loss, has the number of the batch and does not count, and a program's own clock has none. So a program that hangs on what another gives takes the worker down once. (Today it does so for good, and no other program keeps its state.) To blame is the scope whose function ran, so a source that has been replaced meanwhile is not. In shared memory the worker writes whose function runs, as now. Without it: the programs of the lost batch are handed out one at a time, and the one that is alone when the worker is lost again is it, so the worker is lost twice.

**Time** is an event of a frame. A program with a clock gets the time since its last, if it is shown and up to date; `ui.tick` caps a step at 0.1 s as now, so time it slept through is not made up. A step that fails is put back, and the clock stands until something else changes. If only the picture fails, time goes on.

## 6. A batch

One is out at a time. What changes meanwhile goes in the next.

```
to the worker   { run, drop: [scope…], turns: [{ scope, source?, fields: [slot, value | handle…],
                  wants: [output, no | tell | send…], actions? | refused?, dt? }…] }
back            { run, turns: [{ scope, actions done: n, set | failed: why |
                  shapes changed, outputs: [output, changed | value | none | failed: why…], size?: none | [w, h], clock: on | off }…] }
```

| Each delta | is against |
|---|---|
| fields, wants | the batch this scope was last handed (§2); a new scope: none, so all |
| an output | what was last said of it to this scope's readers. *Send it* where it was *say when it changes* sends it whole, changed or not. Failed, none and well again are each said. |
| shapes, outputs, size | what this scope last had counted; a new scope: nothing, and the picture is replaced whole. A turn that failed adds its changes to the next. |

- **Late.** The frame waits for a batch as long as now (8 ms); nothing else can happen meanwhile, the engine's thread stands still. Past that the frame is shown with what there is, and says `pending`. Edits come, the graph settles as always, and nothing is handed out: there is one worker. When the answer comes, stages *above* the late one go first, then from the bottom again. So a program that is always late, or dragged all the time, does not starve what reads it.
- **A turn on a mix** (a late answer, and other inputs that are newer) is the one case in which that happens. Its picture is marked `stale` and it runs again. An action in it counts, since all that came before it is done (§4). So does a step.
- **A packet Rust cannot read,** or one that does not answer what was asked, is a fault of our own code: the worker is taken as lost, since it counts what it sent as told, and the batch's programs are handed out one at a time to find whose it is. The whole packet is checked before any of it is taken in: whose turns, no more actions than were sent, and shapes that fit.

**What the document keeps for a program:** its scope; its picture; its waiting actions; whether its clock runs, and since when; why it failed. Which fields are newer, and whether it has work, its cell says. Whether it is out, the batch says.

**What stays of today's rules,** by name: `initial` (§2); a size settles within two pixels and two passes (`keep`); `debounce`, which gives the program work only when its fields have rested; the numbers that `settled` waits by, now the batch a scope was handed and the batch it answered; `pending` for whoever asks is "to run or out, and needed", so a hidden program with changed fields is not pending and the editor can rest.

**Values** have one door: whatever a program says goes through `data()` where it is said, inside its turn, with the reader's own limits. Past it, packing cannot fail. A handle stands for what went through that door. What goes to the worker is written as what comes back is (`tell.rs` and `unpack.ts`, `pack.ts` and `query/live.rs`): the same tags, so a value is the same by every way. (First built as JSON, which cost 420 µs for 10,000 numbers, and had no NaN, no infinity and no typed arrays.) One thing Rust cannot tell apart: a number that is NaN by itself and `null` are both nothing, and come as `null` through a formula. In a list a gap is NaN on both ways.

**Many numbers, two kinds** (the user, 27 December). Neither ever becomes the other unless the author says so, or whoever takes it asks for a list.

| | A list `[1, 2, 3]` | A typed array `Float32Array` |
|---|---|---|
| For | everyday values | heavy data |
| A formula | does anything with it | passes it on whole, or reads its `len`, `min`, `max`, `first`, `last` or `at(…)`. Else it fails, and says to do it in a program or to make a list with `series(…)` |
| An action, a file, undo | yes | no: an action that sets one is refused. State of the session is in no file, so an `on` may keep one there |
| To another program | copied as raw numbers, if a formula stands between | stays where it is: Rust passes on which it is of what the output holds, though it went through a formula, a record or a component |
| Into a component | as it is | a port of the type `series` or `list(…)` makes it a list, for its formulas work on all of it (so `std:plot` takes both); a port `any` passes it on whole. `repeat.each` counts its numbers |
| Drawn | yes | yes |
| The same | when all its numbers are | when it is of the same kind and all its numbers are |

So heavy data never comes back from Rust to a program. That is a rule and no optimisation: a formula has no way to make another typed array. (Two exceptions, both rare: after the worker is lost, what Rust still holds is sent whole. So is one that came a second time with the same numbers, if a formula reads it: nothing changed, so Rust keeps the first, and that is no longer the one the worker holds.) `array.rs` has the kind in Rust, `data()` in `live.ts` the door.

**What must stay open for large data and for plugins** ([shared-memory.md](shared-memory.md)): a handle names who holds the value, a program in the worker or, one day, a *feed* (a simulation in wasm or another process that hands over whole frames). Drawing may become a reader of its own kind, which needs the bytes and not the values. A feed is never in a batch: its frame comes from outside, once a tick (built for JavaScript in the page, [§4 there](shared-memory.md)). Sharing the graph's values themselves was looked at and is not wanted: once a program is late both sides run at once, and it would read a new `a` with an old `b`.

**Without shared memory** nothing of this changes but the waiting: the published site has none (GitHub Pages sends no isolation headers), so there every answer is a late one.

## 7. How it is known to work

**A second way of working it out, to compare with.** The test's programs come from a small family (sums, counters, state that begins again with an input, switches that fail, sizes, clocks, actions). The test follows the same steps itself, one after the other, without a worker, and keeps what each param, state, picture and action *may* be by now. Mostly that is one thing. It is more where signals leave it open: values that came and went while a program had no turn (2, then 1 again) may have made its state begin again or not; a lost worker makes all states begin again; an action and an undo in one moment may go either way. At rest the document must be one of these. That catches what is lost, which the first test did not: it accepted an action that did nothing. (Built, for params, state and pictures. It fails some 11 of 50 seeds on today's code.)

- **Steps at random:** params, sources, bindings (direct, with a default, through a formula, through layout, to another program with the same value), circles made and undone, pages shown and hidden, actions one after the other, of several programs on one param, and with edits between, strokes faster than their program, inputs with limits, formulas that fail, a text that shows a program's output in its own row, a hang on what another gives, undo and redo, programs deleted and brought back, late answers, a worker lost at any moment, programs that never end, one-time reads.
- **In between,** at each frame: no program ran on a mix unless something was late (each writes down the version of what it read), nothing hidden had a turn that nobody needed, nothing ran twice without a reason, the worker was not lost more than once for one edit (twice without shared memory).
- **Values:** random ones, also strange, from a program to Rust and back. **Bytes:** random damage to good packets, and random packets, into the reader and what applies them. No panic, and the picture as before or a good one.
- **By name:** `src-native/src/programs_cases.rs` has the council's cases as the shortest document and steps that show each. Eight of fourteen fail on the code before this.
- **Done means:** the test finds each of the 36 faults when it is put back (as a patch, where one can be), and 20,000 runs of 40 steps find none, native and in Chrome. The pair no slower.

**If it finds another *kind* of fault once §2 is built, the design is wrong:** stop and say so.

## 8. Every event in every state

What the graph knows is in brackets. A cell says what happens to the program itself; what reads it follows by the graph.

A program is in the first state from the left that fits.

| | An input fails, or in a circle | To blame, or its making failed | Out in a batch | Not needed | No scope | At rest, or has work |
|---|---|---|---|---|---|---|
| **A field changes** | looked at again | made again, if to blame by the rule in §5 | noted by its number, runs again | noted | [has work] | [has work] |
| **Source, or which inputs** | noted | made again | its picture counts, its action does not; then it goes, for a new scope | noted | [has work] | new scope |
| **Bound to another program** | a field changes, or it leaves the circle | ← a field changes | ← | ← | ← | ← |
| **Needed again** | – | – | – | has work, if anything is newer than its batch or it has no scope | – | – |
| **Not needed any more** | – | – | the answer counts | – | – | no more turns |
| **Action's turn to be decided** (§4) | refused, with the reason | refused, with the reason | waits its turn (§4) | is needed for it | made, then the action | its turn (§4) |
| **An answer with a write comes,** and is refused | state put back, said, without a turn | – | state put back, said | same | said | same |
| or is limited | written; the action is over | – | written; the field says what is so | same | written | same |
| **Frame of a clock** | no | no | the time adds up, to 0.1 s | no | no | a step, if it is shown |
| **A step throws** | – | – | put back; the clock stands until a change | same | – | – |
| **The picture fails** | – | – | last picture and outputs stand; state and clock go on | same | – | – |
| **Making it fails** | – | – | no scope; the last picture and what was given stand; actions refused | same | – | – |
| **Worker lost** | no scope; an action that was out goes again | stays to blame | no scope; to blame, or its action goes again | no scope | – | no scope, has work |
| **Deleted** (once all that follows is done) | forgotten | forgotten | the answer is dropped | dropped | forgotten | dropped, actions refused |
| **What it reads can no longer be had** | – | – | noted | noted | its input fails, and names who | its input fails, and names who |
| **An output is wanted, or no longer** | noted | noted | noted | is needed for it | noted | has work, if wanted and not there |

Undo of a deletion makes a program as new: its state begins again.

This table is the specification. Each row and column is a kind the random test can choose, and it counts how often each cell was tried.

## 9. What the council's sequences become

| First round | |
|---|---|
| Rust refuses a producer's drawing after its follower ran on it | It refuses a property, not a turn (§3). |
| A is replaced while a batch with A and B is out | They are never in one batch (§2). |
| Two clicks; an edit and its undo in between | The second sees what the first wrote; later edits stand (§4). |
| A refused or limited write, no input changed | The worker never held it (§4). |
| A hidden producer; bound to another with the same value | Needed by what is shown (§5); another handle (§2). |
| A clock step that throws · a packet that says made and went · a function through a link · looking at a broken output | §3 and §5 · checked wholly first (§6) · one door (§6) · its own failure (§2) |
| A slow clock starves its reader | Stages above the late one first (§6). |
| An innocent program's action when the worker is lost | Goes again (§4). |

| Second round | |
|---|---|
| A follower that hangs brings the worker down for ever | Only what an edit after the loss changed lifts blame (§5). |
| An old action writes for a program that was replaced | Refused (§4). |
| Two programs add to one param at once | One action at a time, over all (§4). |
| An action on a mix, or one that never comes | It waits for what came before it, and for nothing else (§4). |
| An output asked for that has not changed · failed and well again | Sent whole · each is said (§6). |
| An action on a program with a failed input | Refused at once (§4). |
| States of §8 that overlap | They have an order (§8). |
| A text with a program's output in the program's row is "a cycle" | Cut at `_ui.size` (§2). |
| Formulas wait for a slow program that is not theirs | They never wait (§2). |
| A stroke queues up behind its program | Steps that write nothing share a turn (§4). |
| `size → layout → B`, and an action of B | Boxes are among what came before it (§4). |
| A pass that halts: callers of `run`, false circles, heights of stages | The pass does not halt (§2). |

| Third round | |
|---|---|
| A click after an increment that a late program has not passed on yet | What an earlier action wrote is an event before it (§2, §4). |
| A handle outlives its value | It fails when the worker is lost; blame no longer hangs on handles (§5). |
| An input that fails only for a moment, and an action that is refused for it | Decided when what came before is done (§4). |
| An action whose own write breaks its input | The action is over with the write (§4). |
| A box that never rests | Told eight times for one number, and no more (§2). |
| Dragged through a value that hangs, and on | What came while it hung is later than the batch (§5). |
| A maker that hangs, and one that reads it | Its input fails, and names it (§5, §8). |
| A hidden program whose box a shown text needs | The box carries need (§2). |
| A repeat that counts one less for a moment | A deletion counts when all is done (§5). |

## 10. Size and steps

| | Now | After |
|---|---:|---:|
| `query.rs`, the half for programs, and `lib.rs`'s (`visit_queries`, `live_asks`, `take_live`, `follows` …) | about 900 | about 620, in `programs.rs` |
| `graph.rs`: `programs_after`; then the native cell, handles, stages | 55 | about 160 |
| `live_runner.ts`, `code_models.ts` | 240 | about 140 |
| `live_models.ts` | 248 | about 140 |
| `live.ts`: rest, going on, `given` | about 40 | about 30 |
| the hosts in `engine/` and `src-native/` | about 160 | about 130 |

**It came out longer, not shorter:** 208 lines more, after the fifth round of review on the code, where this plan guessed 400 fewer. Its own rule was to stop and ask then, and the user is asked before it is merged.

| | Before | Now |
|---|---:|---:|
| (as first built) | | |
| `query.rs` and `lib.rs`, the halves for programs, against `programs.rs` | 852 | 880 |
| `graph.rs`: inputs by field, stages, handles, failures, numbered events, `beneath`, circles | | +257 |
| `query/live.rs` | 538 | 612 |
| The worker's side in TypeScript | | −177 |
| The hosts in `engine/` and `src-native/` | | −51 |

The worker's side is a third smaller and decides nothing. The guess left out what the council's rounds then added to the design: an event has a number that goes with everything that follows from it, an action has two halves, a lost worker has a program to blame, and an output fails for itself. None of these was there before, and most of the 45 faults were one of them.

**Otherwise than written:**
- A program is any node of type `code_model`, whatever its source.
- An output that is newly wanted is a failure, "has not come yet", until it is given, and says so to who reads it (§2). A program that never answered and has no `initial` is the same.
- What a host has already brought is taken in before the next batch goes. Else a loss would be held against the batch after it, and so on for ever. A program that was alone in its batch is to blame, whatever the worker says.
- Only a named output goes from one program to another in the worker. One that reads all of another's reads them as a formula does, through Rust. All of them as one link had rules of its own on both sides, and four faults in two rounds.
- An action that hangs is dropped with all that went in the same turn, and the program is made again without them. It is to blame only if it then hangs by itself.
- A turn leaves nothing to do behind, also the first half of an action: the signals of all programs have one queue, and what is left would run in another's turn.
- A step that fails is told like a refused action: all else in that turn is drawn.
- An action that is refused before it is sent ends its stroke (`undo` 1), and takes nothing back of the one before it, as one whose write is refused does (`undo` 2). While an input of the program fails it can have no turn, and until then its picture stays as the stroke left it.
- A field fails if any part of its value is an output that failed.
- What a deleted program gave counts for nobody, though the worker may still have it.
- A shape's number is never used twice, also not by a program that was deleted for good and brought back.
- The inputs of a hidden program that is asked for are worked out too.

- What is edited is noted when the edit was good, and what comes back (an undone deletion) or is made anew counts as edited. A change of session state, the theme, the fonts or the selection is an event too.
- Why an action came to nothing, or that it hung, is said until something changes after that is known, or a later one works. An edit that was made while the action was out does not take it away: it may be the reason. Why a clock's step failed is said until an input changes, also one on its way.

**After the sixth round** (27 December): lists and typed arrays (§6), the batch in bytes, and twelve faults, each with a case by name. Some 500 lines more, of which 330 are the two new files, with the reader's side in `unpack.ts` as the third.

**After the seventh round** (27 December): twelve more, nearly all where a typed array met a part of the document that knew only lists: an `on`, unbinding, a typed port, `repeat.each`, the plot. A file refuses it in one place (`op.rs`), and a type that asks for a list makes one in one place (`types.rs`).

**After the eighth round** (27 December), which looked only at those: five more, all small. A failed step of a clock and a failed action are told apart in the packet; a typed array is refused in a relation and a solved pose too; the outputs that are asked for are counted, and not those that are declared; `-0` is `0` in Rust as in JavaScript; `series(…)` of a series is that series. Opus found one more: a click that works takes away why the one before it did not. So did Astra, looking at these: a program with too many outputs is told so before its drawing is worked out, or that would be lost.

**Checked:** the random test (§7) has losses, deletions, circles, clocks, strokes, hangs, motion, links to all of a program and boxes from a layout in it, and 20,000 seeds of 40 steps are clean. It found some ten faults in the first build of this, and four more once it had what the fourth and fifth reviews of the code asked for. All are put right. Each was at an event that §8 names, and none asked for another structure. All of the council's sequences pass by name (`programs_cases.rs`). Speed is the same: on six pages of the pair the page's thread and the programs take 5.5 to 25 million instructions a frame, within 4% of before and to both sides of it.

**Not done of §7:** the checks in between (each frame, not only at rest), the random test in Chrome (it runs in the native app's JavaScript engine), and putting each old fault back to see it found.

1. **The test first,** against the code as it is: the events of §8. It must find what the councils found. Measure a stage on the demo's pages.
2. **Programs as cells:** fields, outputs, stages, handles, one batch out. The worker's order and all marks go in the same step.
3. **Scopes:** made in one way, hidden, replaced, lost, to blame.
4. **Actions and time.**
5. **The door for values.**

## 11. The council on the design

**First design,** 26 December: Astra 6/10, Opus 6/10. Both: the text took away marks that were the only record of a rule, and did not write the rules down (now §8); two parts of the program decided the order; outputs were one record; the test could not see a lost action. Taken: Rust as the only order and an edge for each output (Astra), numbers in place of marks, the table, looking kept apart from failing, a refused packet as a lost worker (Opus), no putting away, no bytes towards the worker.

**Third design,** 26 December: Astra 7/10, *not yet*, for four rules; Opus 8/10, *build it now*, with four sentences to put right. All eight are in. None was about the structure. Opus built the stages on `graph.rs` in ten lines and they were exact through 749 tests; `relevel` must compare height **and** stage before it stops.

**Second design,** 26 December: Astra 7/10, Opus 7/10. Both would keep the architecture and named what must change for 9; all of it is in (§9). The largest: a pass that halts at a program does not fit `graph.rs`, whose `run` is called from ten places that read finished values straight after. Now it does not halt.

Not taken:
- *Rust must be able to refuse a turn after it was good* (Astra, first round). It need not (§3), and then nobody has to be told to take anything back. Both now agree.
- *Rust sends the worker the order and the worker keeps to it* (Opus, first round). Then a program again runs on what the document has not taken in. It now agrees.

## 12. What may be wrong with it

- **A step in the chain is a crossing.** Good for 4 steps. Measured in the native app on 27 December, a frame with one small number: 40 programs side by side 0.18 ms, 40 in a row 0.47 ms, 40 in a row with a formula between each two 0.51 ms. So it is the length that costs, and neither the number of programs nor the formulas. Twelve cylindrical plots of nine parts each (data, bounds, three axes, their ticks, a legend, with formulas between; 108 programs) take 0.76 ms and four crossings, as one plot does. If real documents ever wait more than 1 ms a frame for crossings: several stages in one batch, with Rust's own evaluator in the worker for the formulas between, and not a second one in JavaScript.
- **A list through a formula is copied** down to the program: 10,000 numbers some 0.2 ms a step, where a typed array costs what a straight link does. 100,000 in four steps come too late.
- **One slow program holds up all other programs,** also those that do not read it. It did already: there is one worker. Formulas and layouts go on.
- **A hidden program keeps its memory.**
- **A program that hangs on whatever it is given,** while something plays that it reads, brings the worker down again and again, as today.
- **An action that writes takes two crossings, and actions wait for each other.**
- **An input that is added begins the state again.**
- **Whole values.** A list of 10,000 numbers that changes in one place crosses whole when Rust reads it. Not addressed.
