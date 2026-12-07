# Setups, lines and runs

**Status:** Note, 2026-12-06. The direction the user chose for Iron's pedagogy and
time model, from a design conversation on 2026-12-03 to 2026-12-06. It is not a spec
yet and nothing here is built. **Where it disagrees with an older note, this note
wins**: future analysis and decisions should start here. The older notes that it
revises carry a banner pointing here (§11).
**Sequencing (the user):** finish the lower-level engine work in `handoff-engine.md`
first; design this properly afterwards.

---

## 1. How the question came up

`EN-20` gives each composition its own time: a playhead and a live time. The council
asked for one decision first: when two pages at different playheads picture the same
entity, which playhead does it follow? Every answer was awkward:

- **Share one entity across pages:** a page shows something driven by another page's
  timeline, one it can neither see nor scrub.
- **Forbid page clips from keying a shared entity:** too restrictive. Bringing an entity
  into a narrative would warn you to remove it from other pages.
- **One instance per page:** this loses "it is the same laser". Correcting the laser's
  RFID tag should update every lesson that shows it.

The user's diagnosis: one word, "entity", covers two different things.

- **The thing itself:** the laser outside of time. Its tag, its calibration, its look,
  what model it is. Fix one of these anywhere and every view should see the fix.
- **The thing in a situation:** the laser on a student's bench in one lesson, or the
  same laser misbehaving in a senior scientist's debugging lesson. Each has its own
  memory (a startup routine part-way through, energy counted, pulses in flight) and its
  own time.

So the program needs a clearer way to say what has memory and what is timeless. It also
needs pedagogy primitives that are intuitive for people.

## 2. Inspiration

| Field | What it does | What we take |
|---|---|---|
| **Theatre** | The set is built once. Each scene says how it is dressed when the lights come up ("at rise: lamp on, door open"), and then it is performed. Props are the same props in every scene. | A place, its arrangements, and performance as a separate thing |
| **Film and animation** | Assets (a rig, a set) are kept apart from shots. Pixar's USD names alternative arrangements of one asset as variants, picked per shot. A continuity supervisor tracks the state of each prop from scene to scene. | Named arrangements of one asset; the shot owns time |
| **Game engines** | Bethesda's editor has base objects (a "Guard", with its outfit) and references placed in the world. Unreal's Sequencer possesses an actor already in the level, or spawns its own. Quest stages change the world ("after stage 3 the bridge is broken"). A player starts from a save, acts freely, and saves again. | Timeless facts versus placed occurrences; world changes as switches; free play; saving creates a world |
| **Chess books** | The board is timeless. A position is a named arrangement. A lesson is a line of moves between positions, sometimes branching, with commentary. Playing it out is where time happens. | The clearest model of a lesson |
| **Explorable explanations** (Bret Victor, Nicky Case, PhET) | One live model; each paragraph sets it up, then lets it run while you read. | Text that drives setups |
| **Programs and processes** | A program is the text; a process is one execution of it, with its own memory. | A run is a line brought to life |

What they share: **what tells a world's variants apart is arrangement, not time.** Time
only exists while something is being performed.

## 3. Five ideas

| Idea | What it is | Examples | Older word |
|---|---|---|---|
| **Place** | Where: a space and what is in it | the 3D lab, a schematic page | composition |
| **Setup** | A named arrangement of a place: what is where, what is on, what is plugged into what | "alignment bench", "fault: cracked fiber", the lab as it is today | state (narrative note §3.2) |
| **Change** | An arrow from one setup to another, possibly taking time (an animation is a change with a duration) | "connect the fiber", "after realignment" | move (narrative note §3.3) |
| **Line** | An ordering of changes, with commentary, goals and possibly branches | a lesson, a slide deck, a lab notebook, a mission's guidance | narrative (narrative note §3.5) |
| **Run** | A line brought to life: one performance of it, with its own memory and its own time | a student working through a lesson; a presenter giving a talk; a player exploring | (new) |

**Memory lives only where there is a clock, and clocks live in runs.** Places, setups,
changes and lines are timeless. A component's definition, a variant of it and "the
laser, tag 1234" are timeless too. Only a run has a startup routine part-way through, an
accumulator's total, or pulses in flight.

So the laser's facts live with the thing and flow into every run that shows it, while
each run keeps its own memory. The bench lesson and the debugging lesson are two runs.
Correcting the tag changes both, and neither run's energy count leaks into the other.

## 4. Setups and reality

Setups have different degrees of connection to reality:

- **The twin:** a setup kept as close as possible to the lab as it is, changed by
  **recorded** changes (something happened in the lab). This is the "universal lab
  state" of `projects-labs-and-server.md` §3.2, now just one kind of setup.
- **Imagined setups** branch off the twin, or off each other: possible equipment,
  planned experiments, faults for teaching, what-ifs. They are changed by **authored**
  changes.

Setups replace the idea that one composition must model the lab at every moment of time
and every moment you might imagine. A place has as many setups as you need, each a named
arrangement, each saying only how it differs from the one it comes from.

## 5. Runs and how they are paced

A run is a line brought to life. Runs differ in what paces them:

- **Played:** a clock drives it, as in an animation or a video.
- **Presented:** a person advances it, as with slides and talk in between. Time still
  exists inside each step (the laser's startup routine plays while you talk), but the
  steps move on clicks.
- **Free:** there is no line, and someone acts in the world (§6).

All three are runs; only the pacing differs. Stepping through slides is a run, just as
playing an animation is.

## 6. The free actor: the game case

A player, or an engineer at the bench, is a run with no line, or a loose one:

- **It starts from a setup:** a new game is the starting setup, and "load game" is any
  setup.
- **The actor makes the changes.** Each thing they do is a recorded change, so a
  playthrough reads like a lab notebook.
- **Missions are goals:** conditions on the setup ("light reaches the detector"), with a
  check, and optionally a line offered as guidance (narrative note §3.4: goals are
  conditions on states, not points on a path).
- **Saving creates a setup.** "Save" turns where the run is now into a new setup, with a
  record of how it got there. Players don't edit the setup they started from; they make
  a new one beside it. That is how an actor "creates a changed world".
- **Promoting a save to the twin** would be a deliberate act, like merging: it says the
  lab physically changed.

## 7. Slides, and what happens to memory between setups

A slide deck can be stored as one setup per slide, or as one setup with overrides per
step (patches.md's "this slide only" and "from here on"). These are two encodings of the
same thing, and the person should not have to choose: they see slides, and what changes
between them.

So runs are not confined to one setup. A run walks a line, and the line passes through
setups. The real question is what happens to the run's memory when it reaches the next
setup. Film has two answers, and both are needed:

- **Continue:** the change is applied to the live world. The laser keeps running and the
  fiber is connected in front of you, as a quest stage changes the world around a player
  who keeps playing.
- **Cut:** start the next setup fresh, as a film cuts to the next morning.

Each change could say which it is, with a default (continue within a scene, cut between
scenes).

## 8. Two kinds of nesting

- **Space nests.** A lab contains benches and a bench contains a laser. A lab setup can
  choose a setup for each bench ("bench 2: fault"), as USD nests variant choices. This is
  compositions inside a master composition.
- **Time nests.** A lesson step runs the laser's startup routine, which has its own clock
  inside the step's clock: an After Effects precomp with its own time, a run inside a
  run.

Keeping the two apart is what stops time from becoming the thing that tells a world's
variants apart, which the user was wary of.

## 9. The simple case stays simple

Most documents never meet these ideas. For them **a page is a place with one setup and
one run**: its sandbox, with a live clock and a timeline. That is what `EN-20` builds.
Setups appear when someone wants a second arrangement of the same place; lines appear
when someone starts teaching; separate runs appear when the same line is performed more
than once, or a lesson should not share memory with the sandbox.

## 10. Today's pieces, read in these terms

- **Compositions** are places, and today each is also its own single setup and run.
- **Entities** carry the thing's facts **and** its memory. This note separates the two:
  the facts stay with the entity; the memory belongs to a run. Until runs exist, a page
  is its own run, so an entity pictured on two pages shares one memory (the case that
  started this, §1).
- **Machines** (component behaviour) are part of the timeless thing. A run gives them
  state, and a line triggers them by setting a state input (promotion-to-behaviour.md §3
  still holds).
- **The planned slides and takes (`EN-16`)** are setups and changes. The patches spec's
  region editing ("this slide only", "from here on", widen, narrow, split) is how a
  person edits a setup relative to the one it comes from. Its **ghosts** (a second
  simulation racing the first) are two runs side by side.
- **The narrative panel** is a line's surface: text, plus blocks that show places.
- **A page's timeline** is what a played run shows.

## 11. What this revises in older documents

Each of these now carries a banner pointing here.

| Document | Still holds | Revised by this note |
|---|---|---|
| `notes/narrative-layer-and-storage-primitives.md` | §3: states, moves and narratives (here setups, changes and lines); recorded versus authored; knowledge separate from design; goals as conditions | §6.4 and §6.7: the narrative's position as "per-view workspace state" and the narrative as the owner of clocks. Time and memory now belong to a **run** of a line, and a line can be run more than once |
| `notes/time-machines-and-scenarios.md` | Kinds of driver; free exploration as "no scenario, the viewer is the driver"; the time map | §3: "signals live on entity ports and every composition reads them at the same clock time" holds only **within one run**. A lesson's scenario is a line's changes; its observation stays |
| `notes/projects-labs-and-server.md` | Facts about instruments live with the facility, and have owners | §3.2–3.3: the twin is one kind of **setup**, changed by recorded changes. Instances there are timeless facts, and their state belongs to runs |
| `notes/promotion-to-behaviour.md` | Lesson animation belongs to the lesson and behaviour to the component; promotion | §3's open `EN-20` question (which playhead an instance follows) is answered here in the long run: each run has its own memory, so pages never share a hidden timeline once pages can be separate runs |
| `specs/patches.md` | Layer D for **machine states** (`EN-15`); region editing | Decks, takes, ghosts and narrative arrows (§4 scenarios 1, 3, 4): redo them from this note before `EN-16` |
| `vision/09_entities-compositions-and-ports.md` | Entities as identity across compositions; figures; hub-and-spoke linking | §9's lesson as ordered steps, and the entity as the holder of state: state belongs to a run |
| `handoff-engine.md` | — | `EN-20`: a proposed interim rule for its entity playhead question (below); `EN-16` waits for a spec written from this note |

**Interim rule for `EN-20` (proposed, for the user to confirm).** Until runs exist, an
entity pictured on several pages keeps one memory, as today. Clips that key its inputs
may come from one page only. This is a stopgap that lets `EN-20` proceed; this note's
long-term answer replaces it.

## 12. Open questions

1. **Should a run be visible as a thing,** such as "Lesson A, run 3" with stop and
   restart, or just "the lesson is playing"?
2. **Is the twin special:** the default setup every page starts in, with imagined setups
   always marked as departures from it?
3. **Promoting a save:** when a free run saves a setup, is "make this the twin" a
   deliberate act like merging, recording that the lab physically changed?
4. **Branching lines:** does a lesson need "if the student does X" branches early, or
   can goals with checks cover it at first?
5. **Where does a run's memory start:** at the component's initial state (the startup
   routine runs again in every lesson), or copied from another run, as a take that
   starts where another left off?
6. **Where does an edit go by default:** to the thing (its facts, every run sees it), or
   to the current setup? Candidates: ports declared as facts or as situational; a "here
   only" or "everywhere" switch per edit; local by default with an explicit "push to the
   thing" (Figma's way).
7. **Are wires facts or setup?** "The bench as built" suggests facts, but a debugging
   lesson might cut a fiber.
