# 2026-12-01: fuzz-button pads and stripline traces, then a drag that did not work

From the bridge log, `.agents/agent-logs/2026-11-30.jsonl` (the file is named by
local date; the turns are stamped `2026-12-01T01:17Z`–`01:35Z`). Recommendations
drawn from it: `AF-21`–`AF-28` in [`recommendations.md`](recommendations.md). Unlike
the earlier sessions, the feedback is mostly about **how the agent works**: proving a
behaviour works, and expressing one change applied to many existing nodes.

## What happened

| Turn | Transport | User asked | Outcome |
|---|---|---|---|
| `8e7f2f71` | `claude:local:opus:high` | Draw a routing between fuzz-button pads and centre traces in a high-density polyimide stripline cable (photo attached) so I can modify it | **Failed in 1.1 s:** "Claude did not return a successful text result", no usage, no reply |
| `0ee6d806` | same | are you working? | Same failure, 1.0 s |
| `8b947a4f` | `codex:local` | (the drawing request again) | Applied v4 in 204 s: 21 numbered pad groups (24–44), each with its blue trace following the group; pads 24 and 44 estimated where the photo was cropped |
| `2e73c23d` | same | you can use screenshots to refine | 3 pictures and 2 edits (v5, then v18 with 12 merged), 116 s: labels centred, traces reaching their gold landings, a `$rims` layer |
| `bd3dbf6e` | same | Is there a way to link the trace ends to the via locations, so dragging the centre lines rotates the vias around their numbered clamp pad? | Attempt 1 failed, 21 × `child_not_admitted`: "#B (path) does not admit a on child". Attempt 2 applied (v19, 189 s total): per trace, a `Via pivot` group, 4 reparents of the via's pieces into it, the landing rim's `x`/`y` rewritten with `sin`/`cos` of the pivot's angle, the path's `d` bound to the rim, and a `Draggable trace` group holding the path and an `on event="drag"` |
| `855d465e` | same | Write a comprehensive report on the harness; the linking step apparently did not work; explain where you were made to write markup pedantically | Prose (below) |

The edit for trace 25 (one of 21 alike, from attempt 2):

```xml
<group in="#1T" after="#4P" id="$a25" name="Via pivot 25" y="37"><group id="$v25" y="-37"/></group>
<reparent id="#1V" in="$v25"/>
<reparent id="#1W" in="$v25"/>
<reparent id="#1X" in="$v25"/>
<reparent id="#1Y" in="$v25"/>
<set id="#4Q" x="{= #1T.transform2d.x + 37*sin($a25.transform2d.rot)}" y="{= #1T.transform2d.y + 37*(1-cos($a25.transform2d.rot))}"/>
<set id="#C" d="{= with(x = #4Q.transform2d.x, line(47,9,47,155) + line(47,155,x,315) + line(x,315,x,#4Q.transform2d.y))}"/>
<group in="#A" id="$g25" name="Draggable trace 25"><on id="$d25" name="Swing via 25" event="drag" write.target="$a25" write.prop="transform2d.rot" write.to="{= $a25.transform2d.rot + $d25.on.dx / 55}"/></group>
<reparent id="#C" in="$g25"/>
```

### Checked after the session

- **The agent's first suspect is probably wrong.** It guessed a selection or move
  gesture took the drag. In the select tool, a press whose deepest hit node has an
  ancestor listening for `drag` becomes the document's action, ahead of selection
  (`src/bevy_app/select.rs`, `control_at` at ~774: `handlers(node, "drag")` on
  `chain.last()`; then `Gesture::Action` at ~3408 calling `Store::pointer_action`).
  So the open questions are whether the 1.6-unit stroke is hit at all (paths get
  `PATH_HIT = 5` of padding in `geom.rs:228`, which is for bounds; check the hit test
  itself), and whether the write lands (the handler writes `transform2d.rot` on a
  group in another layer). Nobody has dragged it; `AF-21` is the tool to find out.
- **Points across groups already exist.** An `empty` with an `anchor` facet publishes
  its position in composition space as `anchor.wx`/`wy`/`wrot`
  (`src/iron_document/src/anchor.rs`, `positions`). The agent instead copied the
  pivot's trigonometry into the rim (`37*sin(…)`), which it called "the same spatial
  relationship authored twice". The core prompt (`src-ui/model/manifest.ts`) does not
  teach anchors for this. (`AF-24`)
- **The drag payload already has the pointer's local position.** `on.x`/`on.y` are
  the pointer in the listening node's space (`facet.rs`, the `On` facet), so a
  pointer-following swing (`atan2`) is possible today; the prompt's drag example only
  shows `dx`. (`AF-26`)
- **The Claude failures hide their cause.** `scripts/agent-bridge/runtimes.ts:330`
  replaces any error result with the fixed message, dropping `subtype` and `result`.
  The same message ended two turns on 2026-11-06. (`AF-28`)

## The agent's report, verbatim

> # Iron agent harness review: stripline routing
>
> **Iron represented the linkage, but the harness didn't establish that a pointer drag could drive it.** The current document contains 21 trace-to-via bindings and 21 drag handlers. That's enough to inspect the intended behavior statically. It isn't enough to tell whether the editor picked the right object, dispatched the drag, or wrote the pivot angle. My earlier response should have distinguished "the document accepted the edit" from "the gesture works."
>
> ## What was supposed to happen
>
> Dragging a blue center trace sideways should rotate its small gold via around the center of the numbered red clamp pad. The clamp pad and the trace's upper entry point should stay fixed. The trace should reshape so its lower endpoint stays on the moving via.
>
> For **Trace 25**, the saved document makes the chain explicit:
>
> | Stage | What the document says |
> |---|---|
> | Pointer input | The `Draggable trace 25` group (`#5m`) contains the thin blue path (`#C`) and a drag handler (`#5n`). |
> | State update | The handler is configured to add horizontal pointer travel divided by 55 to `Via pivot 25`'s rotation (`#56`). |
> | Via motion | The visible via and its short red connection sit inside that pivot, offset from the clamp-pad center. The separate white landing rim (`#4Q`) computes its position from the same angle. |
> | Trace update | The blue path reads the rim's `x` and `y` for its endpoint. Its upper entry stays fixed. |
>
> That is a reasonable dependency chain. There's no obvious missing endpoint reference in the saved document, and the initial geometry agrees with the formulas at zero rotation. But that's also why a static screenshot can look correct while the gesture does nothing: **the initial image is the same whether the drag handler works or never fires.**
>
> ## Where it likely failed
>
> The first attempt, as reported in the conversation, was rejected because the handler was attached directly to a path. The revision put each path and handler inside a group. Version 19 shows those groups and handlers were saved. What it doesn't show is that the group became a usable drag target.
>
> **My first suspect is hit testing or drag ownership, not the geometry binding.** The visible path is a 1.6-unit stroke, with no explicit wider hit region. The wrapper groups also have no explicit interaction affordance in the view. I assumed that because an event on a descendant can reach its parent, dragging the stroke would start a drag that reaches the parent. Those are different guarantees: bubbling only helps after the editor has picked a target and started a gesture. I can't tell from the document whether the stroke was missed, a selection or move gesture took precedence, or the custom action ran and failed to write.
>
> The `to="0"` shown on every handler doesn't resolve that question. At the initial state, zero is consistent with both a working expression and a handler that never ran. The missing evidence is a **before-and-after read during an actual drag**.
>
> I would debug one trace before touching the other 20:
>
> 1. **Set Trace 25's pivot to a known nonzero angle.** At `+0.2` radians, its landing should move about **7.4 document units right and 0.7 down**. The gold via, white rim, and blue endpoint should move together, while the numbered pad and the trace's upper entry remain fixed. This isolates the geometry from the gesture.
> 2. **Drag the lower blue segment sideways and inspect the event and write.** Which node was hit? Which handler ran? What `dx` did it receive? Was the write to the pivot accepted, and what angle resulted?
> 3. **Check what the gesture feels like.** The current handler is an angle scrubber, not direct manipulation: near its initial position, Trace 25's endpoint travels only about two-thirds as far horizontally as the pointer. At larger angles it moves nonlinearly. That wouldn't explain a completely dead drag, but it matters once the drag works. I'd make the lower segment follow the pointer horizontally within a defined swing range, while keeping the entry fixed.
>
> I should have done this as a one-trace prototype before rolling out the same untested gesture to all 21.
>
> ## Where the authoring got tedious
>
> The edit format is good at **small, precise changes to existing objects**. Stable IDs, aliases for new nodes, version checks, and a single undo transaction are all worth keeping. The friction starts when the change is naturally expressed as "apply this behavior to every numbered route," but the authoring interface makes me express it as a long sequence of operations on opaque IDs.
>
> - **One repeated change became a migration.** I had to add 21 pivots, reparent four existing pieces per via (**84 reparent operations**), and then wire up 21 rims, paths, and drag handlers. Most of that was bookkeeping. One wrong ID could connect a trace to the neighboring via and still leave a plausible-looking drawing at rest.
> - **The same spatial relationship had to be authored twice.** The via moved because it was nested under a rotating group. The landing rim needed equivalent trigonometry because it lived in a different drawing layer, behind the traces. That means changes to pivot positions or offsets can make the two disagree. A point reference that can be read in another group's coordinate space would remove the duplicated math.
> - **Repeats exist, but they don't solve this migration on their own.** Starting from scratch, I could use keyed records for pad number, via offset, trace entry, and initial position, with 24 and 44 as explicit edge exceptions. That's much better than typing 21 variants. Here, the objects already existed, preserving their IDs mattered, and the drawing used separate layers for rims, traces, and pads. I wanted to *apply a shared behavior to existing nodes*, not replace the drawing with derived copies. Those are two distinct capabilities.
> - **The view spends a lot of space on geometry that doesn't help debug interaction.** The full tree is useful for auditing IDs, but to understand this failure I needed four things: the hit target, the handler, the pivot, and its downstream geometry. The connection view can help with the static dependency chain. It can't tell me what the dispatcher did on a particular drag.
>
> ## What I'd build first
>
> | Priority | Improvement | Why it matters |
> |---|---|---|
> | **1** | **An interaction inspector and a drag probe for the harness.** Given a gesture, report the hit node, gesture owner, event payload, fired handlers, and writes with before/after values or rejection reasons. Let the harness send a test drag and read the resulting leaves. | This would turn "the drag didn't work" into a specific diagnosis. A screenshot is still valuable, but it is not an interaction test. |
> | **2** | **First-class hit areas independent of drawing style.** Let a skinny path have a wider screen-space hit stroke, and let an action declare which gesture it owns. Show the hit area in a debug overlay. | A 1.6-unit trace should look thin without demanding a nearly pixel-perfect drag or competing ambiguously with selection. |
> | **3** | **Named anchors with coordinate-space conversion.** Let a route endpoint and a background rim both read the same named via center, even when they live in different groups or layers. | The via center becomes a single source of truth. The engine handles transforms; the author doesn't have to reimplement them with sine and cosine. |
> | **4** | **Batch authoring that preserves identity.** Support a scoped operation over an explicit keyed pairing of existing traces and pads. Preview the matched pairs and flag missing or duplicate matches. Separately, make keyed templates convenient for new drawings. | This cuts out the repeated markup without sacrificing stable IDs, individual edits, or edge exceptions. |
>
> I'd keep the low-level XML as the precise, inspectable form of an edit. I wouldn't make it the only authoring surface. For this task, the high-level operation was simply: **pair each trace with its via, pivot the via about its clamp pad, and make the trace drag drive that pivot.** The biggest improvement would be to let the agent express that once, test it on one route, and then apply it to the rest with evidence that it works.
