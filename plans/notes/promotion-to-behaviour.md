# Promotion: authored steps become a component's behaviour

**Status:** proposed 2026-11-29 (the user). Council review pending. Where it lands in the
work order: §7.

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

This also settles the open `EN-20` question of which playhead an instance follows:
behaviour runs on the progress whoever sets the state drives (M5, M6); lesson animation
runs on its page's playhead. Two pages at different playheads that both set one
instance's state are a conflict only while both run, which is `EN-16`'s takes.

## 4. One verb over any ordered steps

Promotion takes **an ordered series of stopping points plus the motion between them**.
Every source has that shape:

| Source | Stopping points | Motion between them |
|---|---|---|
| A page's timeline | the selected clips' keys | the keys' interpolation and easing |
| A slide deck (`EN-16`) | the selected span of slides | each slide arrow's field diff (patches.md §3.3), plus authored tweens |
| A narrative | the selected steps | each step's arrow |

The result is a machine on the component:
- **States:** one per stopping point, named from the slide, key or step, renamable. A
  state's pose is the values of the promoted properties at that point.
- **Transitions:** between consecutive points, holding the motion as tweens against
  progress (M4, M5). A chain of slides gives a chain-shaped machine; a branching
  narrative gives a graph. If the component already has a machine, the new states join
  it, and a state matching an existing pose is reused.
- **The source is rewritten** to set the state at each point (a slide's override, a
  timeline key on the state argument, a narrative step's held override). Stepping
  through the deck or playing the timeline looks the same as before.

## 5. What the command asks

1. **Which properties.** Only what was on the selected instance(s) by default. A callout
   arrow, highlight or caption stays with the lesson. The user can move properties in or
   out; this is patches.md §3.4's *split*.
2. **Which component.** The instance's component, so every instance of it gains the
   behaviour; or, if the user wants it on this instance only, a variant first
   (`extends`), and this instance switches to it.
3. **What becomes an input.** A value that should differ between uses (the beam's colour,
   the warm-up time) becomes a port the states read, rather than a constant.
4. **Absolute or relative.** Poses are absolute by default. A motion that should apply
   from wherever the instance is (a nudge, a 30% zoom) is relative, as the narrative
   note's move templates are (§6.3).
5. **Structure that appears.** A part a slide adds (the beam as a new shape) moves into
   the component, shown by state with `when` (patches.md §3.2). The command says so
   before it does it.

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
| **P1. Timeline clips → machine** for one instance: states from keys, transitions from the keyed motion, the clip replaced by keys on the state argument; the property split and "make it an input" | machines (built); clips owned by a composition (`EN-20`) | after `EN-20`'s engine part |
| **P2. Slides and narrative steps → machine**; states stored as unordered-axis patches; promoting a patch re-homes it from the deck's ordered axis onto the component's state axis | `EN-15` (patches, machine poses as patches), `EN-16` (decks) | in `EN-16` |
| **P3. Several instances:** composite components (B) and move templates (C) | P1; the narrative note §6.3 | after P2, when a user case asks |
| **The agent:** `<promote from="#clip …" to="#component" states="off on"/>` (or slides), and the view lists a component's machine with provenance back to the lesson it came from | P1 | with P1 |

## 8. Open questions for the council

1. Is promotion one verb, or two (promote timeline animation, promote slides and steps)?
   The sources differ in storage today.
2. Should the source keep a provenance link to the behaviour it became (so "edit the
   behaviour" is reachable from the slide), and should un-promoting (inlining a
   behaviour back into a lesson) exist?
3. When a promoted pose matches an existing state, reuse it silently, or ask?
4. Does a promoted transition's timing belong to the component (M5 says the component
   owns *what*, the driver owns *when and how fast*), so a slide's duration becomes the
   driver's, not the transition's?
5. Is P1 worth building before `EN-15`, given that `EN-15` changes how states are stored?
