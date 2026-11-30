# Agent feedback: recommendations (`AF`)

Work drawn from the built-in agent's own feedback on the harness. Nothing here is
built yet. Sources are in this folder; read [`README.md`](README.md) first, which says
why each item starts with a check in code rather than taking the agent's diagnosis as
given.

Suggested order: `AF-4` (a likely real bug, and it decides what `AF-1` must explain),
then `AF-3` (small, removes a whole class of failed first attempts), `AF-1`, `AF-2`,
then `AF-6`/`AF-7` (prompt docs, once the behaviour they describe is settled), `AF-5`,
`AF-8`.

Principles that apply to all of them: the model's reads are computed on demand for
what it asks, never the whole document (`compute what is asked`); breaking changes to
markup and views are welcome, so prefer the clean form over a compatible one
(`AGENTS.md`); every document change is an op through `iron_document`.

| Key | Recommendation | Size | Source turns |
|---|---|---|---|
| `AF-1` | A layout report: what the solver did, per parent and child | M | 6, 7 |
| `AF-2` | Composition-space bounds in the model's view | S–M | 3, 4, 7 |
| `AF-3` | No ambiguous bare fields: `w` on a group | S | 5, 7 |
| `AF-4` | Nested layout groups as grid items overlapped at the origin | S–M (investigate first) | 6, 7 |
| `AF-5` | `.by` says which rule produced a value, not only who owns it | S | 7 |
| `AF-6` | A worked nested-card example in the layout topic | S | 7 |
| `AF-7` | A supported padded-card pattern: background follows size, content drives height | M (design) | 7 |
| `AF-8` | Show where a leaf's value comes from (binding vs resolved token) | S | 3 |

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

**What happened.** On a group, bare `w`/`h` resolve to the first facet with that field
in registry order (`markup.rs` module doc), which is `group_clip`, not `size`. The
agent wrote `w="340"` meaning the layout size, the group got a clip frame, and its
bindings `{= $panel.size.w}` failed with `binding reads $panel.size.w, but $panel has
no size component` (`op.rs:605`). The view also prints `w="340"` on the group, so
reading it back does not say what to write.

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

**What the agent said** (turn 3). "A border's resolved color is visible in the view,
but the binding is what keeps it theme-aware", and asked to "make each leaf's effective
source easy to spot".

**Verify first.** What the view prints for a leaf bound to a token or formula today
(`markup.rs`: `k.bind="e"` is printed beside the value). If that already shows the
binding, this is a prompt note, not code: tell the model in the core prompt that the
`.bind` form is the one to edit and the plain value is resolved. Otherwise print it.
