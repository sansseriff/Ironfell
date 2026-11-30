# 2026-11-30: panel and cards, then auto-layout

Scope `model:document` chat, one conversation of 8 turns, transport
`codex:local:priority`. Recommendations drawn from it are `AF-1`–`AF-8` in
[`recommendations.md`](recommendations.md).

## What happened

| Turn | User asked | Outcome |
|---|---|---|
| 0–2 | Make a mock-up with shapes and text (a content panel, two "Goal" cards); straighten and align; tighten, less rounding, light grey and coloured borders | Edits applied. Built by hand: rect for the panel, each card a group (position) holding a rect (size) and a label |
| 3 | What do you spend most of your time thinking about? | Prose (below) |
| 4 | What bookkeeping? What logic would computed bounds remove? | Prose (below) |
| 5 | Make the same thing to the left with the built-in layout solver (flexbox/auto layout) | 2 attempts. Attempt 1 failed: `binding reads $panel.size.w, but $panel has no size component` (×3, for `$panel`, `$colors`, `$info`). The agent had written bare `w`/`h` on the groups, which went to `group_clip`, so no `size` facet existed. Attempt 2 wrote `size.w`/`size.h` and applied (v13). Result: a `stack_y` holding a padded panel group and a 2-column grid of padded card groups, each with an absolute background rect bound to `{= $card.size.w}` |
| 6 | Take snapshots of your work and improve | Snapshot showed the two nested card groups **overlapping**: widths right, positions not layout-driven (no `x.by`). The agent flattened it (v14): the grid group `#V` took the panel rect and both card rects as direct grid items (`layout.rows="224 66"`, panel `span_x=2`), and the labels became `layout_item.absolute` with positions bound to their rect plus padding (`x="{= #b.transform2d.x + 16}"`). Second snapshot matched the original |
| 7 | Write up your comments and concerns about the harness and layout API | Prose (below) |

The edit that overlapped (turn 5, applied) and the flattening edit (turn 6) are
kept verbatim at the end as the repro for `AF-4`.

## The agent's answers, verbatim

### Turn 3: what takes time

> For edits like these, the most involved part is turning a phrase like **"tighten it up"** into concrete layout choices while preserving what you already approved. I don't have a timing breakdown, but I can describe the main checks:
>
> - **Design intent.** "Tighten it up" could mean smaller gaps, less padding, shorter cards, or a smaller overall footprint. The previous request also established that everything should stay straight and aligned.
> - **Geometry across nested nodes.** The two cards have local widths of 164, but their groups sit at x=56 and x=232. Checking `164 + 12 + 164 = 340` confirms that the cards, including their gap, span exactly the same width as the main panel.
> - **Edit targeting.** Moving a card means editing its group; changing its border means editing the rectangle inside it. A border's resolved color is visible in the view, but the binding is what keeps it theme-aware.
>
> If you're looking for an app feature that would reduce that work, **show computed bounds in composition coordinates alongside local coordinates**, and make each leaf's effective source easy to spot. That would remove a lot of bookkeeping without taking away the design judgment.

### Turn 4: the bookkeeping

> The bookkeeping is translating **"these edges should line up"** into coordinates stored on different nodes. In this document, the main panel stores its position and size on one rectangle. Each goal card splits that information across a group (position) and a child rectangle (size).
>
> | Shape | How its horizontal bounds are computed | Bounds in `main` |
> |---|---|---|
> | Main panel `#4` | Starts at 56, width 340 | 56–396 |
> | Colors card `#7` | Group `#6` starts at 56; child starts at local 0, width 164 | 56–220 |
> | New info card `#A` | Group `#9` starts at 232; child starts at local 0, width 164 | 232–396 |
>
> That confirms that the outside edges align and the card gap is `232 − 220 = 12`. Vertically, the panel ends at `44 + 224 = 268`, and the cards start at `280`, so that gap is also 12.
>
> **With computed bounds in the view**, I could read the edges directly instead of reconstructing them from parent offsets and child sizes. That matters more with nested, scaled, or rotated groups. I'd still decide *which* edges should align and *which* node to edit: move `#9` to move the whole New info card, resize `#A` to change its box, or edit `#B` to move only its label.
>
> For the app, I'd add **composition-space geometry bounds** (`left`, `top`, `right`, `bottom`) alongside the existing local fields, and label them as excluding stroke and shadow. That keeps two questions distinct: **"Where is it?"** and **"What do I change to move it?"**

### Turn 5: the failed first attempt

> The bare `w` and `h` on groups went to the clipping frame, not the layout size. This revision uses `size.w` and `size.h` explicitly.

### Turn 6: snapshots

> The second snapshot confirms the auto-layout copy on the left visually matches the original on the right. The panels and cards line up, with matching 12 px gaps and label padding. No further visual edits needed.
>
> The first snapshot also surfaced a useful developer clue: the nested groups got the expected widths, but their positions weren't marked as layout-driven, and the cards overlapped. In the flat grid, the rectangles' positions and widths are marked as layout-driven, and the labels follow those positions. That narrows down where to investigate without assuming a cause in the Rust solver.

### Turn 7: comments and concerns about the harness and layout API

> The biggest improvement would be to make the harness answer **"What did the layout solver actually do?"** without making me infer it from a snapshot, omitted fields, and a handful of `*.by` annotations. The grid syntax was straightforward once I knew which fields to write. The expensive part was diagnosing why the nested version didn't land where I expected.
>
> **What needed fixing**
>
> | Issue | What happened | What would help |
> |---|---|---|
> | **Bare `w` and `h` are ambiguous on groups.** | My first attempt set the clipping frame dimensions rather than the layout dimensions. The fix was to write `size.w` and `size.h` explicitly. The current view still prints `w="340"` on the group, so it's not obvious from the output what to write back. | Print qualified names whenever facets share a field. Warn on ambiguous shorthand in edits: "`w` resolves to `group_clip.w`; use `size.w` for layout size." |
> | **The nested layout failure wasn't diagnosable from the view.** | In the earlier attempt, the two card groups had the expected widths but overlapped, and their positions weren't marked as layout-driven. Flattening them into a grid with the rectangles as direct children worked. That narrows the problem, but doesn't tell me whether I authored the nested groups incorrectly, the adapter treated them differently, or the solver returned positions that weren't applied. | Show whether each child participated in its parent's layout, its assigned cell, and the box the solver returned. If a child was excluded, say why. |
> | **`by` shows ownership, but not always the reason.** | `#X.x.by="#V"` is useful: the grid owns the panel's x position. But `#V.h.by="#1"` says the composition owns the grid's 302 px height without explaining that result. The geometry is consistent with `224 + 12 + 66`, but the view doesn't say which sizing rule produced it. | Distinguish the node that owns the result from the rule that produced it: e.g., "height: 302 px; resolved from two fixed rows plus a 12 px row gap," if that's what happened. |
>
> **What still took too much bookkeeping**
>
> - **Checking alignment meant reconstructing boxes.** I had to add parent offsets to child positions, then add widths and heights to compare edges. Show composition-space geometry bounds alongside local coordinates, labeled as excluding stroke and shadow. Then a 12 px gap is a direct comparison, even across nested groups.
> - **I had to infer the rules for nested sizing.** A small worked example would help more than a longer field list: a fixed-width, hug-height parent containing a fill-width nested grid, with two equal columns and padding inside each card. Show which dimensions come from the parent, which come from the child, and what happens when `fill` meets `hug` on the same axis. Also clarify whether grid `gap` affects both axes or whether `row_gap` is always separate.
> - **The final result is only partly auto-layout.** The grid handles panel and card positions and widths. The row heights are fixed, and the labels are absolute children bound to the rectangles' solved positions plus padding. That works for this copy, but the labels don't contribute to sizing; longer or wrapped text won't grow the cards. Document a supported pattern for a padded card whose background follows its size and whose content can drive its height.
>
> **What I'd build first**
>
> 1. **A compact layout report after an edit**, or on demand: parent mode and sizing, resolved tracks and gaps, and each child's participation, cell, solved box, and sizing reason. Include composition-space bounds.
> 2. **Unambiguous, copyable field names** in the document view, especially for collisions like `size.w` versus `group_clip.w`.
> 3. **A nested-card example that doubles as a regression test.** Assert that the nested cards land in distinct columns, that resizing the parent redistributes their widths, and that padding survives. If a nested group is unsupported in that role, assert that the harness explains why instead of silently leaving both at the origin.
>
> Snapshots are worth keeping: they made the overlap obvious and let me check the workaround visually. But a snapshot tells me **that** layout failed, not **why**. The layout report is the change that would have saved the most iteration here.

## Repro edits

Turn 5, attempt 2 (applied at v13; the two card groups overlapped):

```xml
<edit expect-version="12">
  <group in="#1" name="Auto-layout copy" x="-308" y="44" size.w="340" layout.mode="stack_y" layout.sizing_w="fixed" layout.sizing_h="hug" layout.gap="12">
    <group id="$panel" name="LLM content panel layout" size.w="340" size.h="224" layout_item.w="fill" layout.mode="stack_y" layout.sizing_w="fixed" layout.sizing_h="fixed" layout.pad_l="17.4" layout.pad_t="18.5">
      <rect name="LLM content panel background" layout_item.absolute="true" w="{= $panel.size.w}" h="{= $panel.size.h}" tl="12" tr="12" br="12" bl="12" fill.color="@surface" stroke.color="@axis" stroke.width="1.5"/>
      <text name="LLM content label" content="Other LLM content here" font.size="20" fill.color="@ink"/>
    </group>
    <group name="Goal cards grid" size.w="340" size.h="66" layout_item.w="fill" layout.mode="grid" layout.sizing_w="fixed" layout.sizing_h="fixed" layout.columns="1fr 1fr" layout.rows="66" layout.gap="12">
      <group id="$colors" name="Colors goal layout" size.w="164" size.h="66" layout_item.column="1" layout_item.row="1" layout_item.w="fill" layout.mode="stack_y" layout.sizing_w="fixed" layout.sizing_h="fixed" layout.pad_l="16" layout.pad_t="16">
        <rect layout_item.absolute="true" w="{= $colors.size.w}" h="{= $colors.size.h}" tl="8" tr="8" br="8" bl="8" fill.color="@surface" stroke.color="{= mix(@surface, @series-1, 0.55)}" stroke.width="1.5"/>
        <text content="Goal: Colors" font.size="18" fill.color="@ink"/>
      </group>
      <group id="$info" name="New info goal layout" size.w="164" size.h="66" layout_item.column="2" layout_item.row="1" layout_item.w="fill" layout.mode="stack_y" layout.sizing_w="fixed" layout.sizing_h="fixed" layout.pad_l="16" layout.pad_t="16">
        <rect layout_item.absolute="true" w="{= $info.size.w}" h="{= $info.size.h}" tl="8" tr="8" br="8" bl="8" fill.color="@surface" stroke.color="{= mix(@surface, @series-3, 0.55)}" stroke.width="1.5"/>
        <text content="Goal: New info" font.size="18" fill.color="@ink"/>
      </group>
    </group>
  </group>
</edit>
```

Turn 6 workaround (v14): flatten into one grid, labels absolute and bound to their rect.

```xml
<edit expect-version="13">
  <set id="#V" layout.mode="grid" layout.columns="1fr 1fr" layout.rows="224 66" layout.gap="12" layout.row_gap="12"/>
  <reparent id="#X" in="#V"/> <reparent id="#b" in="#V"/> <reparent id="#e" in="#V"/>
  <reparent id="#Y" in="#V"/> <reparent id="#c" in="#V"/> <reparent id="#f" in="#V"/>
  <set id="#X" size.w="340" size.h="224" layout_item.absolute="false" layout_item.column="1" layout_item.row="1" layout_item.span_x="2" layout_item.w="fill"/>
  <set id="#b" size.w="164" size.h="66" layout_item.absolute="false" layout_item.column="1" layout_item.row="2" layout_item.w="fill"/>
  <set id="#e" size.w="164" size.h="66" layout_item.absolute="false" layout_item.column="2" layout_item.row="2" layout_item.w="fill"/>
  <add id="#Y" layout_item.absolute="true"/> <add id="#c" layout_item.absolute="true"/> <add id="#f" layout_item.absolute="true"/>
  <set id="#Y" x="{= #X.transform2d.x + 17.4}" y="{= #X.transform2d.y + 18.5}"/>
  <set id="#c" x="{= #b.transform2d.x + 16}" y="{= #b.transform2d.y + 16}"/>
  <set id="#f" x="{= #e.transform2d.x + 16}" y="{= #e.transform2d.y + 16}"/>
  <delete id="#W"/>
  <delete id="#Z"/>
</edit>
```
