# Agent feedback: recommendations (`AF`)

Work drawn from the built-in agent's own feedback on the harness. Built so far:
`AF-11` (a), (c), (d), by `EN-19`, and `AF-28` (2026-11-30); on 2026-12-01 the straightforward
half of the list (each row says what): `AF-3`, `-9`, `-10`, `-13`, `-19`, `-22`, `-26`, `-27`, `-35`, and parts of `-12`, `-14`, `-18`, `-24`, `-25`, `-29`, `-32`, `-34`. Sources are in this folder; read [`README.md`](README.md) first, which says
why each item starts with a check in code rather than taking the agent's diagnosis as
given.

## Status (2026-12-01, `af88750b`): what is fixed, what is left, and why

A pass over the whole list took every item that was clear in scope and could be
checked by a test the same day. Everything else is left with a reason below. Come
back here first; the table and each item's section say the same per item.

**Fixed** (tests named in each section; full Rust suite, `bun test`, smoke and
`menu.txt` passed):

- `AF-3` ambiguous bare fields: a name several facets share means one of them
  (`color` fill, `w`/`h` size, `opacity` appearance, `count` repeat, `align` font,
  the `BARE` table in `markup.rs`) or is refused naming the choices; the view prints
  each name as an edit would read it (`markup::attr_name`), so a name read back
  writes the same leaf; the child count prints as `children=`. Breaking: bare
  `opacity` was the fill's, bare `w` on a group was its clip frame.
- `AF-9`, `AF-10` history: a long `<edit>`/`<revise>` becomes
  `<edit elided="3 rect, 1 set" chars="…"/>`, other cuts end at a line with
  `[… N characters omitted]` (`fitMessage`, `src-ui/model/conversation.ts`); each
  stored turn ends `[applied v9]` or `[edit not applied]` (`chat/conversation.ts`).
- `AF-13` a `<problems nodes causes>` digest opens a view with problems, one line
  per root cause with what fails with it (`view::problem_digest`).
- `AF-27` refusals name the fix: a child a shape can't hold says to `<wrap>` it; a
  clip on a bound leaf says to animate a let and bind the leaf to it.
- Prompt (`manifest.ts`): HOW TO WORK (`AF-19` best attempt early, `AF-22` prove one
  then roll out, "applied" vs "works", `AF-35` stage big asks), COMMON MISTAKES
  (`AF-18`'s first half), `AF-26` a drag that follows the pointer, `AF-24` (a) an
  anchored empty as a point shared across groups, `AF-32` a per-item let in a repeat.
  The two patterns were checked by tests before the prompt taught them
  (`edit::an_anchor_without_a_port_publishes_its_page_position`,
  `repeat::a_let_in_the_template_is_each_items_own`).

**Partly fixed** (the cheap half; the rest is listed as outstanding):

- `AF-12` views round to 6 significant digits (`view::shown`; a side effect: the
  pendulum golden no longer differs between platforms' libm). Open: solver residuals
  shown as 0, compound units simplified.
- `AF-14` a path shows `bounds=` and each open contour's `ends=` in its own space.
  Open: composition space, which is `AF-2`.
- `AF-25` step 1, `<wrap ids id name/>` (the canvas's Group, `commands::group_ops`).
  Open: step 2.
- `AF-29` (c) a repeat's per-item fields are no longer printed. Open: (a), (b), (d).
- `AF-34` (1) the applied summary has `<facet-added id facet by/>`. Open: (2) dry run.
- `AF-18` common mistakes done. Open: worked `<edit>` examples as test fixtures.
- `AF-32` example done. Open: the duplicate-binding lint (with `AF-13`'s digest).
- `AF-24` (a) done. Open: (b) a conversion into a reader's own space.
- `AF-8` needed no code: the view already prints `attr.bind` beside the value and
  the prompt says the shown value is derived.

**Outstanding, and why:**

| Item | Why it was left | What to do first next time |
|---|---|---|
| `AF-4` nested layout groups overlap | A possible solver bug; needs a repro and a decision on whether nested layout groups must be `contain="both"`. It also decides `AF-1`, `AF-6`, `AF-7` | Reproduce the session's turn 5 edit in `tests/layout.rs` |
| `AF-1` layout report | Waits on `AF-4`: what the report must explain depends on that answer. Medium-sized | After `AF-4` |
| `AF-2` composition-space bounds | Straightforward but touches every shape's printing; wants the existing bounds code (`iron_spatial`/select tool) reused, not a second one, which needs reading first | Find the existing bounds query |
| `AF-5` `.by` gives the rule | Small, but layout's `.by` source is in the solver adapter; better done with `AF-1` | With `AF-1` |
| `AF-6` nested-card example | Must show behaviour that works, so after `AF-4`/`AF-7` | After `AF-4` |
| `AF-7` padded-card pattern | Design question for the user (three options in its section) | Ask |
| `AF-11` (b) linked instances printed in full | Needs care: which args count as "differs from default" through bindings and overrides; measurable but not a quick change | Measure the demo view's instance share |
| `AF-12` residuals and units | Snapping residuals needs the solver's tolerance per cluster; unit simplification needs a derived-unit table in `units.rs` | Small, separate |
| `AF-15` electrical primitives | Large design, belongs to `specs/ports-3d.md` | Ask |
| `AF-16` plot overlays | Demo audit plus an interface choice on `std:plot` | Grep the demos for margin arithmetic |
| `AF-17` account details in Claude CLI calls | Needs a live call captured to see what the CLI adds; may be outside our control | Capture one call |
| `AF-20` effort by request kind | Telling a question from an edit before the call is a judgement call; risks under-thinking real edits | Decide with the user |
| `AF-21` gesture probe | The most valuable remaining item, but medium-sized: an engine read that hit-tests like the select tool, runs `pointer_action` as previews, then cancels | Build next; it also answers `AF-23` |
| `AF-23` hit areas for thin strokes | Verify first with `AF-21` whether the stroke is hit at all | After `AF-21` |
| `AF-25` step 2 keyed per-pair edit | Design; see "Scripting or generators" below for the preferred direction | Decide with the user |
| `AF-29` (a) bound values, (b) live state, (d) quantity units | (a), (b) hide information the agent sometimes needs; a policy choice. (d) needs literals to keep their written unit, a value-model change | Decide (a), (b); check (d) against types-and-units.md |
| `AF-30` multi-stop gradients | Renderer, SVG export and a facet change (stops replace start/end); medium | When a page needs it |
| `AF-31` interference sliders with units | Demo content: moving to `std:slider` reworks the page's formulas and plot args with units; low value for the effort today | With `AF-16`'s demo pass |
| `AF-33` notes between turns | Design; the section argues for measurements and readable references instead | After `AF-2`, `AF-21` |
| `AF-34` (2) dry run | A new edit form and reply; worth it, but the cheap half (facet-added, refused ambiguous names) already catches the bug that prompted it | When the agent still misfires |

**Where to start next time:** `AF-21` (gesture probe), then `AF-4` (then `AF-1`,
`AF-5`, `AF-6`), then `AF-2`. The design questions (`AF-7`, `AF-15`, `AF-20`,
`AF-25` step 2, `AF-29` a/b) go to the user together.

### Scripting or generators (asked 2026-12-01, for `AF-25`)

The user asked whether drawing repeated, computed patterns (the stripline's 21 pads,
vias and traces) needs a scripting layer, such as JavaScript that emits the edit's
XML, and whether that would widen the gap between what the agent and the person see.
Recommendation given, not yet decided: **no general scripting language; keep the
rule in the document.** The session's cost was not typing 84 reparents but that the
pattern's rule (pad n at this column and row, its via at this angle, its trace to the
via) lived only in the agent's head while the document held 21 hand-made copies. A
generator script would make the typing cheap but still discard the rule: the person
sees 84 nodes, and the next change means running the script again or editing copies.
What exists already covers most of it: one repeat over a list of records (n, column,
row, angle), a template holding the pad, label, pivot group, via and an anchored
empty, a trace bound to the anchor, per-item overrides for the exceptions (pads 24
and 44). Layers shows one repeat; both see the same rule. What would help, in order:

1. Pattern helpers in the expression language (for example
   `grid(cols, rows, dx, dy, stagger)` giving records for staggered or hex lattices).
2. A selector-driven verb over existing nodes, as contexts already match
   (`<set select="…">`), with the matches previewed: `AF-25` step 2 without a
   keyed-template design.
3. "Make a repeat from these": turn similar existing nodes into one template and a
   table of their differences, keeping identity, to repair documents drawn by hand.
4. A data table the person edits for a repeat's records.

A sandboxed generator could still serve one-off imports (a netlist), but its output
should land as a repeat and a table, never as flat nodes.

## Suggested order (written before the 2026-12-01 pass)

Suggested order: the two confirmed bugs first, `AF-9` (history silently cut
mid-edit) and `AF-4` (nested layout groups overlap; it also decides what `AF-1` must
explain); then `AF-3` (ambiguous bare fields, raised in two sessions), `AF-10`,
`AF-11` (the view's size, the largest token cost), `AF-13`, `AF-1`, `AF-2`, `AF-12`;
then the prompt items (`AF-6`, `AF-18`, `AF-19`) once the behaviour they describe is
settled; then the rest. `AF-7` and `AF-15` are design questions for the user.

The 2026-12-01 session adds a second theme, **how the agent works**: it can't yet
prove that interactive behaviour works (`AF-21`, `AF-22`), and one change applied to
many existing nodes costs hundreds of ops (`AF-25`). `AF-21` is the most valuable of
those and builds on existing pieces; `AF-28`, `AF-27`, `AF-26`, `AF-22` and `AF-24`'s
prompt half are each under an hour and can go any time.

The 2026-12-01 interference session (`12-01b`, after `EN-19` landed, so its view
complaints are about the new scoped view) found a **third** bare-field bug in as many
sessions (`opacity` went to `fill`, silently). That makes `AF-3` with `AF-34` (dry
run, resolution echoed) the most repeated problem in this folder: do them first among
the non-bug items.

Principles that apply to all of them: the model's reads are computed on demand for
what it asks, never the whole document (`compute what is asked`); breaking changes to
markup and views are welcome, so prefer the clean form over a compatible one
(`AGENTS.md`); every document change is an op through `iron_document`.

| Key | Recommendation | Size | Source (11-30 turns, or session date; `12-01b` is the interference session) |
|---|---|---|---|
| `AF-1` | A layout report: what the solver did, per parent and child | M | 6, 7 |
| `AF-2` | Composition-space bounds in the model's view | S–M | 3, 4, 7 |
| `AF-3` | No ambiguous bare fields: `w` on a group. **Done 2026-12-01:** a shared bare name means one facet (color fill, w/h size, opacity appearance, count repeat, align font) or is refused naming the choices; the view prints names as an edit reads them; child count is `children=` | S | 5, 7 |
| `AF-4` | Nested layout groups as grid items overlapped at the origin | S–M (investigate first) | 6, 7 |
| `AF-5` | `.by` says which rule produced a value, not only who owns it | S | 7 |
| `AF-6` | A worked nested-card example in the layout topic | S | 7 |
| `AF-7` | A supported padded-card pattern: background follows size, content drives height | M (design) | 7 |
| `AF-8` | Show where a leaf's value comes from (binding vs resolved token). **Already so (checked 2026-12-01):** the view prints `attr.bind` beside the value and the prompt says the value is derived | S | 3 |
| `AF-9` | **Bug:** history cuts each message at 8,000 chars, mid-edit, with no marker. **Done 2026-12-01:** long edits in history become `<edit elided="3 rect, 1 set" chars=…/>`; other cuts end at a line with `[… N characters omitted]` | S | 11-25 |
| `AF-10` | The stored turn records whether its edit applied. **Done 2026-12-01:** history appends `[applied v9]` or `[edit not applied]` | S | 11-25 |
| `AF-11` | Scope the view to the request; print the model once; collapse derived instance ports. **Mostly done (`EN-19`, 2026-11-30):** scoped, model printed once; derived instance ports open | L | 11-25 |
| `AF-12` | Readable values: round shown floats, snap solver residuals to 0, simplify units. **Rounding done 2026-12-01** (6 significant digits in views); residuals to 0 and unit simplification open | S–M | 11-25 |
| `AF-13` | A problem digest at the top of the view. **Done 2026-12-01:** `<problems nodes causes>` first in a view, one line per cause with what fails with it | S | 11-25 |
| `AF-14` | Path geometry the model can check without a screenshot. **Done 2026-12-01** in the path's space: `bounds=` and `ends=`; composition space waits on `AF-2` | S | 11-25 |
| `AF-15` | Electrical primitives for real boards: net-ties, port repeats, multi-pin connectors | L (design) | 11-25 |
| `AF-16` | A stable data→px contract for overlays on `std:plot` | S–M | 11-25 |
| `AF-17` | The Claude CLI adapter sends account details the request does not need | S | 11-25 |
| `AF-18` | Worked edits and a "which way to build it" guide in the core prompt. **Common mistakes list done 2026-12-01**; worked edits open | S | 11-06 |
| `AF-19` | Tell the model to send its best attempt early. **Done 2026-12-01** (HOW TO WORK) | XS | 11-06 |
| `AF-20` | Reasoning effort by request kind | S | 11-06 |
| `AF-21` | **A gesture probe:** the agent sends a test drag and reads what fired and what it wrote | M | 12-01 |
| `AF-22` | Prompt: prove a behaviour on one instance, then roll it out; "applied" is not "works". **Done 2026-12-01** (HOW TO WORK) | XS | 12-01 |
| `AF-23` | Hit areas for thin strokes, and a way to see them | S–M (verify first) | 12-01 |
| `AF-24` | Teach anchors for points shared across groups; add a reverse conversion if needed. **(a) done 2026-12-01:** the prompt teaches an anchored empty (works with no port; tested); (b) a reverse conversion open | S | 12-01 |
| `AF-25` | Change many existing nodes at once: a `wrap` verb, and a keyed per-pair edit. **Step 1 done 2026-12-01:** `<wrap ids id name/>` (the canvas's Group); step 2 open (design) | M (design) | 12-01 |
| `AF-26` | Direct-manipulation drags: a worked `on.x`/`on.y` example. **Done 2026-12-01:** a pointer-following `atan2` example | XS | 12-01 |
| `AF-27` | Errors that say what to do instead (`on` under a path). **Done 2026-12-01:** a refused child under a shape says to `<wrap>` it; a clip on a bound leaf says to animate a let | XS | 12-01 |
| `AF-28` | **Bug:** the Claude transport hides why a call failed. **Done 2026-11-30 (`59f18c42`)** | XS | 12-01, 11-06 |
| `AF-29` | Less noise in the view: bound values, live state, template `item="0"`, quantities in their unit. **(c) done 2026-12-01:** a repeat's per-item fields are not printed; (a), (b), (d) open | S–M | 12-01b |
| `AF-30` | Multi-stop gradients, or a fill by function, so a heat strip is one node | M | 12-01b |
| `AF-31` | The interference page's sliders carry units (demo content) | XS | 12-01b |
| `AF-32` | Per-item values in repeats: an example, and a lint for duplicated sibling bindings. **Example done 2026-12-01** (a let in the template is per item; tested); lint open | S | 12-01b |
| `AF-33` | Working notes between turns (or better, measurements and names so none are needed) | M (design) | 12-01b, 11-06 |
| `AF-34` | A dry run for edits, and the applied summary says how names resolved. **(1) done 2026-12-01:** `<facet-added id facet by/>` in the applied summary; (2) the dry run open | S–M | 12-01b |
| `AF-35` | Big asks: propose stages and build the first. **Done 2026-12-01** (HOW TO WORK) | XS | 12-01b |

---

## `AF-1` A layout report

**What the agent said.** "The biggest improvement would be to make the harness answer
'What did the layout solver actually do?' without making me infer it from a snapshot,
omitted fields, and a handful of `*.by` annotations." A snapshot shows *that* layout
failed, not *why*.

**Build.** A compact report for a layout group, on demand (a `<look>` form, see
`inspect.rs` / `reply.rs`) and, briefly, after an edit that creates or changes a
layout group or its items. Per parent: mode, `sizing_w`/`sizing_h`, padding, the
resolved tracks (column and row sizes in px) and gaps, and its own solved box. Per
child: whether it took part (and if not, why: `absolute`, hidden, not a supported
kind, inside a `contain` boundary…), its cell and spans in a grid, its `auto`/`fill`
per axis, and the box the solver returned, in local and composition space (`AF-2`).

**Where.** `src/iron_document/src/layout.rs` (the producer that publishes positions;
the facet docs in `facet.rs` say they are published, never stored), `iron_layout`
(`src/iron_layout`, the Taffy adapter), `inspect.rs`, the model's view (`view.rs`).

**Done when.** The turn 5 repro edit in
[`2026-11-30-layout-session.md`](2026-11-30-layout-session.md) yields a report that
by itself explains where each card group went and why. Test in
`src/iron_document/tests/layout.rs` (or a `reply.rs` test) asserting the report text.

## `AF-2` Composition-space bounds in the model's view

**What the agent said.** Checking alignment meant adding parent offsets to child
positions and widths to compare edges ("Group `#9` starts at 232; child starts at local
0, width 164 → 232–396"). Show `left`/`top`/`right`/`bottom` in composition space next
to the local fields, labelled as geometry bounds excluding stroke and shadow. "That
keeps two questions distinct: 'Where is it?' and 'What do I change to move it?'"

**Verify first.** What the view prints for a shape inside a transformed group today,
and whether a bounds query already exists (`iron_spatial`, the select tool's bounds,
`geometry.rs`). Reuse it; do not add a second bounds computation.

**Build.** A read-only, clearly marked attribute group on each shape the view shows
(for example `bounds="56 280 220 346"` as l t r b, or four `bounds.*` attributes),
never accepted in an edit: an edit that writes it gets an error saying to move the node
with `x`/`y` on the node that owns its position. Only for nodes the view prints.

**Done when.** The session's card layout shows edges that compare directly (cards at
56–220 and 232–396, the panel at 56–396), including inside a scaled or rotated group;
a test covers a nested, transformed case.

## `AF-3` No ambiguous bare fields

**Done 2026-12-01 (`af88750b`).** One meaning or refused (`markup.rs` `BARE`, `attr_name`); `children=` for the child count. Tests: `edit::a_shared_field_name_means_one_facet_or_is_refused_naming_the_choices`. Not built: warnings for leaves with no effect (`fill.*` on an unfilled path); the `facet-added` line covers most of it.

**What happened.** On a group, bare `w`/`h` resolve to the first facet with that field
in registry order (`markup.rs` module doc), which is `group_clip`, not `size`. The
agent wrote `w="340"` meaning the layout size, the group got a clip frame, and its
bindings `{= $panel.size.w}` failed with `binding reads $panel.size.w, but $panel has
no size component` (`op.rs:605`). The view also prints `w="340"` on the group, so
reading it back does not say what to write.

**Also raised 2026-11-25** (circuit-board session): on a repeat group the view
printed `count="2" … count="1"`, `repeat.count` and the number of children under one
name; on paths, bare `opacity="0"`, `width`, `end`, `mode` depend on facet order, and
`opacity="0"` on a stroked path reads as "invisible" but is fill opacity. That session
suggested qualified names in the view while still accepting bare names in edits; this
one suggests refusing ambiguous ones. Do both: print qualified where ambiguous, refuse
only the ambiguous bare names.

**Still open (checked 2026-11-30).** The view sent on 11-30 still printed
`w="340" h="302" … count="6"` on the layout group `#V`, which also has `size.w`.

**Raised a third time, 2026-12-01** ([interference session](2026-12-01-interference-session.md)):
bare `opacity="{= …}"` on four stroke-only paths became `fill.opacity` (fill comes
before appearance), quietly adding a `fill` facet with no visible effect; the fade did
nothing and nobody noticed until the agent re-read. Also `size` (`font.size` on text
vs the `size` facet) and the double `count` again
(`count="6" count.bind="…" item="0" copies="6" count="4"`; print the child count as
`children=`, which `view.rs:162` already does elsewhere). Its added asks: echo
resolution in the applied summary (`#AN: opacity → fill.opacity (facet fill added)`,
in `AF-34`) and warn on leaves with no effect (`fill.*` on a path with no fill,
`stroke.*` at zero width).

**Build.** (Breaking changes welcome.)
1. When a bare field name is carried by more than one of the node type's facets, the
   view prints it qualified (`size.w`, `group_clip.w`), and an edit that writes it
   bare is refused with an error naming the choices: "`w` on a group is ambiguous:
   `size.w` (layout size) or `group_clip.w` (clip frame)". Check which other node
   types and fields have the same collision and treat them alike.
2. The "has no `size` component" error, when the same op set a colliding bare field,
   says so ("you set `w`, which went to `group_clip.w`").
3. Update any prompt text, std markup and demo pages that rely on the bare form
   (`git grep` the std XML in `src/iron_document/src/std*` and `src-ui/model/manifest.ts`).

**Done when.** Tests in the markup/edit tests: bare `w` on a group is refused with
that message; on a `rect` (unambiguous) it still works; the view prints qualified
names only where there is a collision.

## `AF-4` Nested layout groups as grid items overlapped

**What happened.** In the turn 5 edit (verbatim in the session file), a 2-column grid
(`columns="1fr 1fr"`) held two card **groups**, each itself a `stack_y` layout group
with `layout_item.column` 1 and 2, `layout_item.w="fill"`, and an absolute background
rect. They got the expected widths but overlapped at the origin, and their `x` was not
`.by` the grid. With the rects as direct grid items instead (turn 6), positions were
layout-driven and correct. The agent could not tell whether it authored this wrongly,
the adapter treats nested layout groups differently, or solved positions were not
applied.

**Verify first.** Reproduce with the turn 5 edit in a test. One lead: `layout.contain`
(`facet.rs`, the `Layout` doc) says `both` "makes it a box of its own size to its
parent's layout, its content laid out inside it", so nested layout groups may need it,
or a group with its own layout may be skipped as a grid item. Find which.

**Build.** If it is a bug, fix it so nested layout groups place as grid and stack
items. If it is intended (a nested layout group must be `contain="both"`), then either
make the default do the expected thing (preferred: the agent's authoring was the
natural one) or refuse/warn at edit time and have `AF-1`'s report say why the child
was not placed. Never leave both silently at the origin.

**Done when.** A regression test from the session's nested-card structure asserts:
the two cards land in distinct columns with a 12 px gap; resizing the parent
redistributes their widths; padding inside each card survives; their positions are
`.by` the grid.

## `AF-5` `.by` says which rule, not only who owns it

**What the agent said.** `#X.x.by="#V"` (the grid owns the panel's x) is useful, but
`#V.h.by="#1"` says the composition owns the grid's 302 px height without saying why;
the agent reconstructed `224 + 12 + 66`. "Distinguish the node that owns the result
from the rule that produced it."

**Where.** `.by` is printed in `src/iron_document/src/contexts.rs:734` (contexts also
use it to name the rule, e.g. `palette.tools.by="std:free-2d rule 10"`, so the format
already carries a reason there). Check where layout's `.by` comes from.

**Build.** For layout-produced leaves, a short reason with the owner, e.g.
`h.by="#1: hug, rows 224 + 66 + row gap 12"` or a separate `h.why`. Keep it one line;
the long form belongs in `AF-1`'s report.

## `AF-6` A worked nested-card example in the layout topic

**What the agent said.** "A small worked example would help more than a longer field
list": a fixed-width, hug-height parent holding a fill-width nested grid, two equal
columns, padding inside each card. Say which dimensions come from the parent and which
from the child, what `fill` meets `hug` on the same axis does, and whether grid `gap`
covers both axes or `row_gap` is always separate. (The `Layout` facet doc says `gap` is
a grid's column gap and `row_gap` its row gap, but the agent set both to be safe.)

**Where.** The `layout` prompt topic, `src-ui/model/manifest.ts` (`layout:` entry,
around line 343), and `plans/specs/prompt-topics.md` for how topics are chosen.

**Build after** `AF-4` and `AF-7` settle, so the example shows the behaviour that
actually works. Keep the example short; make the `AF-4` regression test use the same
markup so the doc cannot drift from what passes.

## `AF-7` A supported padded-card pattern

**What the agent said.** Its final copy is "only partly auto-layout": row heights are
fixed, and the labels are absolute children bound to the rects' solved positions plus
padding (`x="{= #b.transform2d.x + 16}"`), so text does not size the card and longer or
wrapped text will not grow it. "Document a supported pattern for a padded card whose
background follows its size and whose content can drive its height."

**This is a design question; ask the user before building.** Options to put to them:
(a) document the existing route if one exists (a hug-height layout group with
`contain`, an absolute background rect bound to the group's solved size); (b) a
background/fill on the layout group itself, so a card is one node with padding and
content; (c) an absolute child that can be `fill` on both axes of its parent. Check
first which of these already works, using the session's card as the test case.

## `AF-8` Show where a leaf's value comes from

**Needed no code (checked 2026-12-01).** The view prints `attr.bind` beside the value, and the prompt says the shown value is derived.

**What the agent said** (turn 3). "A border's resolved color is visible in the view,
but the binding is what keeps it theme-aware", and asked to "make each leaf's effective
source easy to spot".

**Verify first.** What the view prints for a leaf bound to a token or formula today
(`markup.rs`: `k.bind="e"` is printed beside the value). If that already shows the
binding, this is a prompt note, not code: tell the model in the core prompt that the
`.bind` form is the one to edit and the plain value is resolved. Otherwise print it.

---

Items from the 2026-11-25 session ([source](2026-11-25-circuit-boards-session.md)).
The view has changed since (EN-18 and others), so re-measure before building `AF-11`.

## `AF-9` History cuts messages mid-edit, silently (confirmed bug)

**Done 2026-12-01 (`af88750b`).** `fitMessage` in `src-ui/model/conversation.ts`. Test: `tests/chat.test.ts`, "history never cuts inside an edit".

**Evidence.** The call for turn `00331cd7` carried the previous assistant message cut
at exactly 8,000 characters, inside an `<equation … rhs="0`, with the next user
message straight after it. The model noticed and said a model imitating its history
"will learn to emit broken edits".

**Where.** `src-ui/model/conversation.ts`, `boundedHistory`: last 12 messages, each
`content.slice(0, Math.min(8000, remaining))`, 48,000 characters in all.

**Still open (checked 2026-11-30 at `e29864f3`).** No commit has touched
`conversation.ts` since 11-25. The 11-30 session never hit it only because every
message stayed under 8,000 characters (the largest was 2,467).

**Build.** Never cut inside an `<edit>`/`<revise>` block or mid-line. Replace a long
edit in history with an explicit marker carrying its outcome, e.g.
`<edit elided="1 group, 64 ports, 32 equations" applied="v9"/>`, and keep the prose
around it. A message still too long after that is cut at a paragraph boundary with
`[… N characters omitted]`. Test `boundedHistory` with an edit longer than the limit.

## `AF-10` The stored turn says whether its edit applied

**Done 2026-12-01 (`af88750b`).** `outcomeLine` in `src-ui/chat/conversation.ts`: `[applied v9]`, `[applied 2 edits v9]` or `[edit not applied]`.

**What the agent said.** The protocol has the model write its summary before the
edit runs; the board turn said "Both boards are now in main" without knowing.

**Build.** When a turn is stored for history, append the outcome the harness saw
(`[applied v3]`, or `[edit failed: …; not applied]`, or the version after revisions).
Pairs with `AF-9`'s marker; one format for both.

## `AF-11` Scope the model's view to the request

**What the agent said.** (a) Every entity is printed twice, in `<model-view>` and again
under `<model id="#m">`. (b) Each of 13 `std:plot` linked instances listed all 33
ports, twice, with boilerplate bindings: ~850 lines meaning "uses the plot
definition". (c) Every request carries the whole document, even a question about the
harness. (d) Its suggestion: the target composition in full, others as one-line
summaries, `<look expand>` on demand.

**Verify first.** Measure the view for the `?demo` scope today (characters per
section) and check what the EN work already scoped.

**Still open (checked 2026-11-30 at `e29864f3`).** Every turn still sends the model
view plus the whole document, unscoped (`src-ui/model/agent.ts:85` and `:89`,
`api.view({ fidelity: 'full', omit_defaults: true })`). Since 11-25, `view.rs` only
gained `<look connections>` (EN-14) and model nodes read from the model root (EN-18);
neither scopes the per-turn view. On 11-25 that view was 316,000–351,000 characters
a call; on 11-30 it was 3,000–5,000, but only because that scope held one small
mock-up, not because anything was scoped. This is the `compute what is
asked` principle applied to the model's read.

**Build.** One printing of each entity. A linked instance shows only args that differ
from the definition's defaults and outputs something reads; the rest behind `<look>`.
The view chosen by the request's target composition, with other compositions summarised
in a line each. Done when the demo view shrinks by a measured amount and the run-iron
agent tests still pass.

**Done by `EN-19` (2026-11-30, `854fac44`): (a), (c) and (d).** Each request now starts
with the document's index (one line per root, with the library's definitions and theme
tokens by name, and which pages are shown), then the shown pages and the selection's
page in full; `<look scope="#id" depth="n"/>` opens anything else. The model view is no
longer sent whole, so no entity is printed twice. On the demo the first read went from
~317,000 characters to ~6,400; the app's first message was 4,431. Fixture agent probes
pass; the live probes are pending (`EN-19`). **Still open: (b)**, a linked instance's
ports and boilerplate bindings printed in full inside a shown page: show only args that
differ from the definition's defaults and outputs something reads.

**Also asked 2026-12-01 (after `EN-19`):** after an edit, send what changed since the
last version, full views on request (the follow-up already says `(unchanged since
your edit)` when nothing changed, `agent.ts`); and cost hints for repeats ("205
copies, about N tokens per view") so the agent reaches for a path function instead.

## `AF-12` Readable values

**Partly done 2026-12-01.** Views round to 6 significant digits (`view::shown`). Open: residuals as 0, unit simplification (see Status).

**What the agent said.** Float noise printed verbatim (`spectrum(0.00000039500000000000003 m)`,
`x="331.9292514938022"`); solver residuals shown as values (ground `-107 yV`, probe
`71 zA`); compound units unsimplified (`s3*K/m2*kg` for `K/W`).

**Build.** In what the view shows (never in stored values): round to a fixed number of
significant digits; show values within the solver's tolerance as `0`; simplify units
to a named derived unit where one matches (`units.rs`). **Float noise still open
(checked 2026-11-30):** the 11-30 view printed `x="73.40124325987631"`.
Again 2026-12-01: `x="180.5338660909096"`, `h="91.23999999999998"`; its suggestion
was about 4 significant figures for derived values. An edit that writes back a
rounded number is fine; the stored value is what the user set.

## `AF-13` A problem digest at the top of the view

**Done 2026-12-01 (`af88750b`).** `view::problem_digest`, prepended by `Store::view`. Test: `reactivity::a_failed_binding_fails_its_readers_and_recovers`. Not built: the lint lines (`AF-32`).

**What the agent said.** The Lorenz accumulators failed (`at takes a series, got
number`) and both plots with them, shown only as `problem=` attributes deep in the
tree. Suggests "3 failing nodes: #Cx, #Cy, #Cz (same cause)" at the top.

**Build.** A short `<problems>` block first in the view: failing nodes grouped by
cause, with the root cause first (problems propagate, reactivity.md), and a count when
long. Could also carry lint the agent noticed: a binding reading a definition's
`port_spec` from outside any instance. Problems are already data (reactivity.md
phases 1–5), so this is a read, not new tracking.

## `AF-14` Path geometry the model can check

**Partly done 2026-12-01.** `bounds=` and `ends=` in the path's own space. Test: `edit::a_paths_view_gives_its_bounds_and_open_ends`. Composition space waits on `AF-2`.

**What the agent said.** `d="16 contours, 48 anchors"` says nothing about whether
traces go where intended; the only check is a screenshot.

**Build.** Beside the summary, the path's bounds and, for open contours, start and end
points (composition space, as `AF-2`); full anchors through `<look>` on demand.

## `AF-15` Electrical primitives for real boards (design; ask the user)

**What the agent said.** Saying "these 16 pairs are shorted" took 32 port_specs and 32
hand-written equations. Asks for: a built-in short/net-tie or pin-map table; repeat for
ports and equations; multi-pin connector ports with a pin map and one mate; connector
compatibility checks (ERM8 with ERF8, male with female; today free text); coax as
signal plus shield; something above DC (trace impedance and length, a frequency or
S-parameter mode, or properties attached for later); clear semantics for unconnected
nets (is `0 V / 0 A` solved or default?).

**Where.** This is largely what [`specs/ports-3d.md`](../specs/ports-3d.md) proposes
(interface kinds as data, contacts, mates; the ERM8→SMP breakout is its first object),
plus `specs/schematic.md`. Fold these points into that spec and ask the user which to
build; do not start separately. The unconnected-net question is small and can go
first: show "not connected" instead of `0 V`.

## `AF-16` A data→px contract for plot overlays

**What the agent said.** Overlays (the oscillator's phase marker, the Fourier plot
point) compute pixels with the plot template's private margins (`+ 54`, `- 70`,
`+ 30`) and will drift if the template changes. The rules now say to mark points in
data coordinates (`marks_x`/`marks_y`).

**Build.** Check the demo pages for overlays still using margins and move them to
marks. For overlays that need pixels, `std:plot` exposes a mapping output (a function
or anchors) as part of its interface (`specs/plot.md`).

## `AF-17` Account details in the Claude CLI call

**What the agent said.** The request carried the user's email though nothing needed
it. **Checked:** Iron's logged call contains no email; the Claude CLI adds account
context of its own under a subscription login. Check whether the adapter
(`scripts/agent-bridge/runtimes.ts`, `specs/agent-runtimes.md`) can stop the CLI
adding it (its settings or flags); if not, note it in the spec as a known property of
that transport.

---

Items from the 2026-11-06 session ([source](2026-11-06-component-session.md)), the
oldest. Its "load reference sections only when needed" was built as prompt topics
(2026-11-09). Check each of these against the current prompt before building.

## `AF-18` Worked edits and a "which way to build it" guide

**Partly done 2026-12-01.** COMMON MISTAKES at the top of the core prompt. Open: worked `<edit>` examples as test fixtures.

**What the agent said.** A visual can be raw shapes, `make-component`, a definition
with a template, or `place def=`; the prompt says what each does but not when to
prefer which. Building a component combined rules from four sections. Two or three
complete `<edit>` blocks for common tasks (a component with a port-bound picture,
placed and connected) "would probably help most". A decision rule: "a standard
component if one fits, `make-component` for reusable shapes, raw shapes for one-off
decoration."

**Where.** The core prompt in `src-ui/model/manifest.ts` (and `specs/prompt-topics.md`).
Make each example a test fixture so it cannot drift from what applies (as `AF-6`).

**Also 2026-12-01:** put a short "common mistakes" list at the **top** of the prompt
(bare-field resolution, `appearance.opacity` vs `fill.opacity`); the rules that matter
most are buried mid-paragraph. Evidence: `arc()` is already in the core prompt
(`manifest.ts`, beside `line()`) and the agent still sampled arcs by hand.

## `AF-19` Tell the model to send its best attempt early

**Done 2026-12-01.** HOW TO WORK in the core prompt.

**What the agent said.** With no preview, it checks ids, syntax and binding rules in
advance; the `<edit-failed>`/`<revise>` loop already makes failure cheap, so say "send
your best attempt; validation will catch errors". One line in the core prompt; check
it is not there already.

## `AF-20` Reasoning effort by request kind

**What the agent said.** Questions and simple property changes could run at low
effort, building new structure at high. Check what `src-ui/model/agent.ts` and the
transports set today, and whether a question-only turn (no `<edit>` expected) can be
told apart before the call.

---

Items from the 2026-12-01 session ([source](2026-12-01-stripline-session.md)): 21
fuzz-button pads whose vias should swing about their clamp pads when a trace is
dragged. The drag reportedly did nothing, and nobody, agent or harness, could say
why.

## `AF-21` A gesture probe for the agent

**What the agent said.** "The initial image is the same whether the drag handler
works or never fires." It needed: the hit node, who owned the gesture, the payload,
which handlers fired, and each write with before and after values or why it was
refused; and the ability to send a test drag and read the result.

**What exists.** `Store::pointer_action(node, "drag", [dx, dy, x, y, delta])`
(`src/iron_document/src/lib.rs` ~2735) previews an action's writes and returns its
name; `listens_for` finds the listener; `cancel_gesture`/`commit_gesture` end it; the
picture capture shows a state; `<look connections>` (EN-14) shows the static chain.
The select tool's hit test and `control_at` (`src/bevy_app/select.rs` ~774) decide
which node a press reaches.

**Build.** A read the model can ask for, in the family of `<look>` and pictures, for
example `<try drag="#C" at="47,300" by="20,0" steps="4"/>`: hit-test the point in
the view (or take the node), report the chain and the listener, run the drag through
`pointer_action` as previews, report each write (leaf, before, after, or the error),
optionally capture a picture mid-drag, then **cancel** so nothing is applied. One
report per try, short. Wire it in `src-ui/model/agent.ts` beside `lookView`, with the
hit test from the engine side (it must use the same hit test as the select tool, not
a second one). Document it in the prompt topic that covers `on` actions.

**Done when.** Run against the session's trace 25 (rebuild it from the edit in the
session file), it says either that the drag reaches `Swing via 25` and moves the
pivot, rim and path end together, or exactly where it stops. Whatever it finds about
the real drag becomes its own fix.

## `AF-22` Prove one instance, then roll out

**Done 2026-12-01.** HOW TO WORK in the core prompt.

**What the agent said.** It rolled an untested gesture out to all 21 traces, and its
reply said the link was made when only the edit had applied. "I should have done this
as a one-trace prototype."

**Build.** Two lines in the core prompt (`src-ui/model/manifest.ts`): when building
behaviour (actions, bindings that move things), make one instance, check it (a
picture at a non-rest value, or `AF-21`'s try), then apply it to the rest; and say
"applied" for what applied and "works" only for what was checked. Overlaps `AF-19`
(send the best attempt early); write them together.

## `AF-23` Hit areas for thin strokes

**What the agent said.** A 1.6-unit trace has no wider hit region; asks for a hit
area independent of drawing style, a way for an action to own its gesture, and a
debug overlay showing hit areas.

**Verify first.** Paths have `PATH_HIT = 5` of padding (`src/iron_document/src/geom.rs:228`),
used for bounds; find whether the stroke hit test itself has a tolerance, whether it
is in screen or document px (a zoomed-out drawing makes document px tiny), and what
`AF-21` reports for the real trace. Ownership is probably fine already: a press on a
node under a listener fires the action ahead of selection (`select.rs` ~774).

**Build if needed.** Hit tolerance in screen px from the contexts' tolerances (as
`slop` is), so a thin line is grabbable at any zoom; a context or facet field for a
wider hit stroke where one shape needs it; hit areas drawn by the render inspector
or chrome when asked. Behaviour belongs in contexts (`specs/contexts.md`,
`specs/affordances.md`), not in new engine flags.

## `AF-24` Points shared across groups: anchors

**(a) done 2026-12-01.** The state topic teaches an anchored empty read across groups; an anchor needs no port (test `edit::an_anchor_without_a_port_publishes_its_page_position`). Open: (b).

**What the agent said.** The via moved by being nested in a rotating group, but the
landing rim lived in another layer, so it re-derived the same point with
`37*sin(rot)` and `37*(1-cos(rot))`. "A point reference that can be read in another
group's coordinate space would remove the duplicated math."

**What exists.** An `empty` with an `anchor` facet publishes its position and facing
in composition space as `anchor.wx`/`wy`/`wrot` (`src/iron_document/src/anchor.rs`,
`positions`). An `empty` inside the pivot group, read by the rim and the path's `d`,
is the single source of truth the agent asked for. The prompt doesn't teach this
outside ports.

**Build.** (a) A short prompt section with that exact pattern (a point inside a moving
group, read from another layer). (b) Check whether anything converts back into a
reader's own space: if the rim's parent is transformed, `wx` is not its local `x`.
If not, add one formula function rather than a new facet (e.g. `local(#reader, wx,
wy)`), so a binding can read a point in its parent's space.

## `AF-25` One change to many existing nodes

**Step 1 done 2026-12-01 (`af88750b`).** `<wrap ids id name/>` in `edit.rs` over `commands::group_ops`. Test: `edit::wrap_puts_existing_nodes_in_a_new_group_where_they_are_drawn`. Step 2: see "Scripting or generators" under Status for the preferred direction.

**What the agent said.** "Apply this behaviour to every numbered route" became 21
pivots, **84 reparents**, and 21 each of rim, path and handler edits on opaque ids;
one wrong id would connect a trace to its neighbour's via and still look right at
rest. Repeats help when drawing from scratch (keyed records, with 24 and 44 as
exceptions) but not here: the nodes existed and their ids mattered. Applying a shared
behaviour to existing nodes and making derived copies "are two distinct capabilities".

**Build, in two steps.**
1. **A `wrap` verb** (small, clearly worth it): `<wrap ids="#1V #1W #1X #1Y" id="$v25"
   name="…" x="…" y="…"/>` makes a group in their common parent at their place in the
   order and moves them in, keeping their drawn positions. 84 reparents become 21
   wraps, and wrapping a path to hang an `on` on it (`AF-27`) becomes one op.
2. **A keyed per-pair edit** (design; ask the user first): a template of ops written
   once over a table of rows naming existing nodes, e.g. rows `n, pad, trace, rim`,
   with `{n}`-style substitution, expanded in Rust (as `<edit>` is planned in
   `markup.rs`/`edit.rs`) into ordinary ops in one transaction. Before applying, the
   reply lists the matched rows and flags missing or duplicate ids. Weigh it against
   leaving this to the model's own text generation: the gain is the check and the
   short edit, not new power. Keep the XML ops as the inspectable form (the agent
   asked for that too).

## `AF-26` Direct-manipulation drags

**Done 2026-12-01.** A follow-the-pointer `atan2` example in the state topic (whose request words now include drag, swing, pivot, follow, anchor).

**What the agent said.** Its handler (`rot + dx / 55`) is an angle scrubber: the via
end moves about two-thirds as far as the pointer and non-linearly. It wanted the
segment to follow the pointer within a swing range.

**What exists.** `on.x`/`on.y` give the pointer in the listening node's own space
(the `On` facet in `facet.rs`), so `write.to="{= clamp(atan2(…), -0.4, 0.4)}"` can
follow the pointer today. The prompt's drag example (`manifest.ts` ~442) shows only
`dx`. **Build:** add a follow-the-pointer example (rotate about a pivot) next to it.

## `AF-27` Errors that say what to do instead

**Done 2026-12-01 (`af88750b`).** `op.rs` (`child_not_admitted` names `<wrap>` when a group would hold both) and `time.rs` (a clip on a bound leaf).

**What happened.** 21 × "#B (path) does not admit a on child"; the agent worked out
the wrapper group itself. **Build:** where an `on` (or other non-drawing child) is
refused under a shape, the error adds the fix: "wrap the path in a group and put the
`on` there; it fires for presses on anything inside". With `AF-25`'s `wrap`, name that
verb. Look for other `child_not_admitted` and refusal errors that have one obvious
fix and add it the same way.

**Also 2026-12-01:** "a leaf may be bound or animated, not both" should add the usual
fix: animate a `let` and bind the leaf to it.

## `AF-28` The Claude transport hides why a call failed (bug)

**What happened.** Both Claude calls in this session ended in about 1 s with "Claude
did not return a successful text result", no usage and no reply; the user switched to
Codex. The same message ended two turns on 2026-11-06.

**Where.** `scripts/agent-bridge/runtimes.ts:330` returns that fixed message whenever
`message.is_error` or `result` is not a string, dropping the CLI's `subtype`, its
`result` text and stderr. **Build:** put those in the error (and the agent log) so
the chat says why (sign-in, rate limit, a bad flag such as the `high` effort, an
oversized prompt). Then find this session's cause from the log.

**Done 2026-11-30 (`59f18c42`).** A `result` line that is not a reply fails with its own
text, else its subtype, terminal reason and API status, and adds "run `claude login`"
when the sign-in is the cause (`claudeFailure`); an exit carries the end of stderr.
Test: `tests/agent-runtime.test.ts`, the fixture's `auth-failure-test`. **This session's
cause, found from the CLI directly:** "Failed to authenticate: OAuth session expired and
could not be refreshed" (the bridge's Claude Code login had expired).

---

Items from the 2026-12-01 interference session ([source](2026-12-01-interference-session.md)):
restyling the double-slit page, ten ideas, "do all of these" stopped after 268 s, then
a small edit with a silent bare-field bug. It ran after `EN-19`, on the scoped view
(12,672 characters for the last turn's read).

## `AF-29` Less noise in the view

**(c) done 2026-12-01.** Repeat and `when` per-item fields are not printed. Open: (a), (b), (d) (see Status).

**What the agent said.** (a) A bound leaf prints value and binding
(`color="#0b0b0bff" color.bind="@ink"`); for tokens and long formulas the value rarely
helps: print the binding, and the value on request or when surprising (NaN, out of
range). (b) Live state that is never saved (an accumulator's `value`, `dt`, `next`)
changes in every view: noise in reasoning and diffs. (c) `item="0"` on a repeat
template reads as an authored value. (d) Quantity literals print normalised
(`0.000000001 m`) instead of as written (`1 nm`).

**Build.** Each is a printing rule in `view.rs`; decide per item and measure the
saving on the demo scope (as `AF-11`). For (a), keep values the model compares
(positions, sizes) and drop them for colour tokens. For (b), leave live state out
unless asked. For (d), keep the unit a literal was written in, if the value keeps it
(`specs/types-and-units.md` says literals keep their unit; check whether printing does).

## `AF-30` Multi-stop gradients, or a fill by function

**What happened.** The screen-pattern strip is 205 rect cells: costly to view, with
seams that make stripes; the agent spent a turn trying and reverting a fix.

**What exists.** The `gradient` facet is two-stop (`facet.rs`, `start`/`end`).

**Build.** Stops as a series (`gradient.stops="{= …}"`, colours at positions, from a
formula), so an intensity pattern is one rect with one bound gradient. Check the
renderer (Vello takes multi-stop gradients) and SVG export
(`specs/svg-import-export.md`). Breaking change welcome: replace `start`/`end` with
stops rather than keeping both.

## `AF-31` The interference page's sliders carry units

The page's sliders are unitless and labelled "µm"/"nm" by hand; the intensity formula
mixes µm, mm and nm and only cancels numerically. `std:slider` has a `unit` port
(`std/slider.xml`). Rebuild them on it, with formulas on real quantities, wherever the
page is seeded (`specs/demo.md`). Demo content, not harness.

## `AF-32` Per-item values in repeats

**Example done 2026-12-01** (repeats topic; test `repeat::a_let_in_the_template_is_each_items_own`). Open: the lint.

**What happened.** Four crest/trough paths in one repeat item each recompute the same
`r`, `h` and `th` with one sign flipped. A per-item `let` in the template is possible
(`specs/repeat.md`), but the prompt doesn't show the pattern.

**Build.** A short example in the repeats topic ("compute once per item, read it from
each child"). Optionally, a lint in `AF-13`'s digest flagging near-duplicate sibling
bindings.

## `AF-33` Notes between turns, or no need for them

**What the agent said.** It can't see its earlier reasoning, so each turn it
re-derives facts like "#A2 is crest spacing in px, the screen is at x=416, slits are
centred at y=300", and asked for a notes `let` or hidden narrative it could write to.
The 2026-11-06 agent said the same.

**But the document already holds those facts.** The view it was sent that turn had
`<let id="#A2" name="crest spacing px" …>`, `<let id="#A3" name="half separation px">`
and `<rect id="#AP" name="screen" x="416" …>`. A scratch pad would duplicate the
document and drift from it. What actually costs it each turn:

1. **References are opaque ids.** Formulas read `#A2.let.value`, `#A3.let.value`; to
   know what a formula means the agent looks each id up elsewhere in the view. Fix:
   print a reference with the name beside it, or let bindings read by name
   (`EN-18b` added name-keyed lookups in their scope; check whether markup can use
   them), so `{= crest_spacing_px * …}` carries its meaning.
2. **Magic numbers are not data.** "Slits centred at y=300" is a literal `300`
   repeated across formulas, not a node, so nothing names it. Fix: prompt guidance
   to name a value used in more than one formula as a `let`, and a lint in `AF-13`'s
   digest for the same literal repeated across sibling bindings.
3. **No way to measure.** Composition-space positions, distances and gaps have to
   be computed by hand from local coordinates, or judged from a screenshot. Fix:
   `AF-2` (composition-space bounds in the view) and a measuring read, e.g.
   `<look measure="#AP #AL"/>` answering each node's bounds in composition space and
   the gaps and alignments between them; `AF-1` (layout report), `AF-14` (path
   geometry) and `AF-21` (gesture probe) are the same idea for layout, paths and
   interaction. Measurements are computed on demand, so they never go stale the way
   notes would.

**Build** 1–3 instead of a notes store. Revisit notes only if the agent still asks
for them after these; then they would be workspace state per scope, like `chats.json`,
never in the document or its undo.

## `AF-34` A dry run for edits, and resolution echoed

**(1) done 2026-12-01.** `<facet-added id facet by/>` in the applied summary. Open: (2) the dry run.

**What the agent said.** A `<dry-run>` returning name resolution, facets that would be
added and binding errors, without applying, "would have caught the opacity bug for
almost nothing"; and the applied summary should say how bare names resolved
(`#AN: opacity → fill.opacity (facet fill added)`).

**Build.** Edits are planned in Rust before they apply (`edit.rs`, `markup.rs`).
(1) Add to the `<applied>` summary a line per bare name resolved and per facet an op
added. Cheap, and it would have caught this bug on the same turn. (2) A dry-run form
of `<edit>` returning that report plus errors, with no transaction. If `AF-3` refuses
ambiguous bare names, (1) shrinks to "facets added", still worth saying.

## `AF-35` Big asks: propose stages and build the first

**Done 2026-12-01.** HOW TO WORK in the core prompt.

**What happened.** Asked to "do all of these" (ten ideas), the agent thought for
268 s until the user stopped it; scaled down to one idea, it took 26 s.

**Build.** One prompt line: for a request spanning several independent features,
build the first one or two, say what's next, and ask before the rest. Pairs with
`AF-20` (effort by request kind) and `AF-22` (prove one, then roll out).
