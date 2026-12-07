# Promotion: authored steps become a component's behaviour

> **Note:** Partly superseded (2026-12-06): §3's open `EN-20` question (which playhead an instance follows) is answered in the long run by [`setups-lines-and-runs.md`](setups-lines-and-runs.md): memory belongs to runs. Promotion itself and the lesson/behaviour rule still hold.

**Status:** proposed 2026-11-29 (the user); revised after a council review the same day
(Opus 6.5/10, Sol 7/10, Neon 7.5/10; §9). **P1 built 2026-12-06 (`EN-22`,
`handoff-engine.md` §4)**; P2 waits on `EN-16`.

Promotion is an **authoring-time refactor**: one transaction of ordinary ops that writes
machine nodes and rewrites the source. No new runtime mechanism, producer or storage.

## 1. The problem

An author builds a lesson or a slide deck step by step: the laser is off on slide B,
warming on C, on (beam visible) on D; or a page's timeline keys the laser's glow and
beam. That is authored content, owned by the lesson. As the document grows, the same
motion should become something the laser *does*: a reusable "turn on" that any lesson,
deck or page picturing a laser can trigger. Today nothing turns the first into the
second.

The user's framing: narratives (state and animation changes tied to natural language)
and components should share concepts, so that an authored sequence of changes can be
packaged as a reproducible unit. That is compositionality across the two systems.

## 2. Vocabulary

| Term | What it is | Lives in |
|---|---|---|
| **Component** (`definition`) | A blueprint: ports, parts, a picture per notation, optionally machines. Encapsulates: outsiders see its ports. | The library |
| **Instance** (node type `entity`) | One thing made from a component, with its own argument values. Exists once; pages show it through **pictures** (`use` nodes with a `figures` relation). The UI says *instance*; the engine's node type stays `entity`. | The model |
| **Machine** | Part of a component's design: states, transitions (each a sub-timeline of tweens on a 0→1 progress), channels. The current state is an input port, so anything that sets an argument sets it (machines.md M1–M8). | Inside a definition |
| **Lesson animation** | Clips and keys on a page's timeline, slide overrides, narrative steps. | The page, deck or narrative |
| **Behaviour** | A machine's states and transitions. | The component |

## 3. The rule

**Lesson animation belongs to the lesson; behaviour belongs to the component.** A lesson
triggers behaviour by setting the instance's state, never by reaching inside it (as
machines.md §0 and the narrative note §6.7 already decide). **Promotion** moves an
animation from the first to the second.

This **narrows** the open `EN-20` question of which playhead an instance follows, but does
not settle it: behaviour runs on the progress whoever sets the state drives (M5, M6), and
lesson animation runs on its page's playhead; but an instance exists once, so two pages
keying its state argument still write one leaf (a paused page can still hold a value).
`EN-20` needs a rule for that, decided with the user, before `EN-16`'s takes.

## 4. One verb over any ordered steps

Promotion takes **an ordered series of stopping points plus the motion between them**.
Every source has that shape:

| Source | Stopping points | Motion between them |
|---|---|---|
| A page's timeline | the selected clips' keys | the keys' interpolation and easing |
| A slide deck (`EN-16`) | the selected span of slides | each slide arrow's field diff (patches.md §3.3), plus authored tweens |
| A narrative | the selected steps | each step's arrow |

Each source has its own **reader**, producing one intermediate: an ordered list of stops,
each `(name, leaf → value)`, and for each leg its motion (key segments with easing, or
"derived" for a slide arrow). One **builder** turns that into ops, writing poses only
through `machine::record` and the `*_ops` helpers (`add_named_state_ops`,
`add_transition_ops`, `add_tween_ops`), so `EN-15`'s change of pose storage carries it.

The result is a machine on the component:
- **A new machine with its own state port** by default, named by the user (`power`),
  beside any the component has (machines.md, "Parents over children": one machine per
  concern, so `vis` and `power` do not multiply). Joining an existing machine is an
  explicit choice.
- **States:** one per stop, named from the slide, key or step, renamable. A state's pose
  is the promoted properties' values there. **Stops:** for timeline clips, the first and
  last moments of the selection by default, more only where the user marks them or where
  every selected clip holds (a union of every clip's key times makes too many states).
  For slides, the slides of the span. A chain gives a chain-shaped machine; a branching
  narrative, a graph.
- **Transitions** between consecutive stops, against progress (M4, M5). Within a leg
  `[T_i, T_{i+1}]` of length `D`, a key segment `[t_a, t_b]` becomes a tween with
  `start = (t_a − T_i)/D`, `end = (t_b − T_i)/D` and the segment's left-key easing; an
  `Animates` offset becomes the tween's start; a `hold` or a discrete value becomes a
  zero-length tween at its key time (machines `mix` switches at 0.5, clips at 1). A
  channel with interior keys inside one leg (a pulse) splits a stop there or is refused
  with the reason; a transition holds tweens only (`registry.rs`), never a clip.
- **Timing:** the component owns the shape (normalized tweens) and a default duration
  (the transition's `ms` = the source leg); each occurrence's duration stays with its
  driver (M5).
- **The source is rewritten:** the state key for leg `i` goes at the leg's **start**
  `T_i` with `span = T_{i+1} − T_i` (a state key starts the transition there; a clip key
  is where a value arrives, so a key at `T_{i+1}` would play a leg late). The first
  stop must equal the instance's state before the clip. Slides get a state override,
  narrative steps a held override, and only the covered part of a slide override is
  removed (`[B, ∞)` may still be needed after the span). Playing or stepping looks the
  same as before.
- **States are never reused silently.** New states by default; an existing state is
  offered in the preview when every channel both set matches exactly.

## 5. What the command asks

1. **Which properties.** Only the selected instance's **template parts** by default (an
   instance leaf maps to its template part, as `machine::record` needs). Not the
   picture's placement on the page (`use` transform: page coordinates do not belong in a
   component), and not the instance's own inputs (`args.*`: one writer per leaf, M7). A
   callout arrow, highlight or caption stays with the lesson; the user can move
   properties in or out (patches.md §3.4's *split*).
2. **The blast radius.** The behaviour goes on the component, so every instance gains it
   and its initial pose. The preview lists the instances whose drawing would change and
   the clips elsewhere that would be refused once the part is driven by a channel
   (a part is bound, animated or machine-driven, never two), and refuses rather than
   breaking them. "This instance only" needs a definition variant (`extends`), which does
   not exist yet: it waits on variants.
3. **What becomes an input.** A value that should differ between uses (the beam's colour,
   the warm-up time) becomes a port the states read, rather than a constant.
4. **Absolute only.** Machine poses are absolute (M3). Motion from wherever a thing is (a
   nudge, a 30% zoom) is a move template's (§6 C), never a machine's.
5. **Appearance is `hidden`.** A part a slide shows or hides is `hidden` in a state's
   pose; `when` only for structure (topology, layout), as patches.md §3.2 says. A part a
   slide adds moves into the component, which the preview says before it does it.

## 6. Several instances at once

When the selection spans several instances (the laser turns on, the beam travels, the
detector lights up), three shapes fit:
- **A. One machine per component**, each promoted separately; the lesson sets each state.
  Simplest; the sequence's timing stays in the lesson.
- **B. A composite component.** The instances become parts of a new component whose own
  machine holds the sequence and drives its parts' states (machines.md "Parents over
  children"). Right when the group is a thing in its own right (an apparatus).
- **C. A move template** (the narrative note §6.3): a library item with typed slots
  ("a source", "a detector"), relative sub-moves and an intent, dropped into a lesson and
  bound there, becoming ordinary moves with a provenance link. Right for choreography
  that is not a thing.

Recommendation: A by default, B when the user names the group, C when the motion should
apply to different things each time.

## 7. Where it lands in the plan

| Step | Needs | Lands |
|---|---|---|
| **P1 (`EN-22`). Timeline clips → machine**, bounded: one instance's template parts; numeric, colour and text channels (`machine::recordable`); a new machine with a named state port; stops first and last unless marked; the property split, "make it an input", the blast-radius preview; one transaction; the agent verb and a small UI (a command on selected clips, a preview dialog). Not: relative motion, variants, merging into an existing machine, interior multi-key curves | machines (built); clips owned by a composition (`EN-20`); pose storage settled (`EN-15`) | after `EN-15`, before `EN-16`. About 550–850 production lines (council estimates), check in before 1,500 |
| **P2. Slides and narrative steps → machine**, through the same builder | `EN-16` (decks); a new cross-scope op that re-homes a deck patch (on instance leaves, in the deck's scope) onto a state patch (on template parts, in the definition's scope), sized when `EN-16` is planned | in `EN-16` |
| **P3. Several instances:** composite components (B) and move templates (C) | P1; the narrative note §6.3 | when a user case asks |

**The agent:** `<promote entity="#laser" clips="#c1 #c2" machine="power" states="off on" at="1 3" props="…"/>`, naming the instance, the source, the stops and the split; it refuses with the same preview text (instances that would change, clips that would break). The view shows the new machine like any other.

## 8. Decided (council, 2026-11-29)

1. **One verb, source-specific readers, one builder.** No shared storage for clips and
   patches (the postmortem's rule: UX uniformity is not engine uniformity).
2. **No stored provenance on the component, no un-promote.** The rewritten source's
   state key already leads to the machine (`inspect`, the state editor); the model never
   holds the lesson (narrative note §6.7). Undo covers a mistake; inlining waits for a
   user.
3. **Never reuse a state silently** (§4).
4. **Timing per M5** (§4).
5. **P1 after `EN-15`** (Sol, Neon; Opus would build it first through the helpers).
   `EN-15` replaces pose storage and brings *split*, so building P1 first writes code it
   replaces.

## 9. Council review (2026-11-29)

| Member | Score | Main points |
|---|---|---|
| Claude Opus 5.5 | 6.5/10 | §3 overclaimed `EN-20`; relative poses contradict M3; `hidden` not `when` for appearance; a new machine, not joining one; stops first/last; the blast radius (other instances, clips that would break); P2's re-home is a new op |
| GPT Sol 6.2 | 7/10 | The exact key-to-transition mapping (the state key at the leg's start); bound P1; remove only the covered part of a slide override; one planner for UI and agent; P1 after `EN-20` and `EN-15` |
| Gemini 4 Neon | 7.5/10 | Targets are template parts only (not placement, not `args`); `extends` for definitions does not exist; interior keys cannot be one tween; discrete values; the agent verb names entity, clips, stops |
