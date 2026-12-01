# 2026-12-01: the interference page's look, then "what seems odd about the API?"

From the bridge log, `.agents/agent-logs/2026-12-01.jsonl` (turns stamped
`19:36Z`–`19:45Z`). Transport `claude:local` (the Claude CLI adapter, which worked
this time). Recommendations drawn from it: new items `AF-29`–`AF-35`, and more
evidence under `AF-3`, `AF-11`, `AF-12`, `AF-18`, `AF-27` in
[`recommendations.md`](recommendations.md).

## What happened

| Turn | User asked | Outcome |
|---|---|---|
| `a523b075` | Improve the interference page's look: better slider colours, more wave-like waves, anything else | 2 attempts, 2 pictures, 40 s, applied v7: wavelength-coloured slider fill, an incident sine wave, bold crests and dashed troughs, a glowing source. Tried widening the 205 cells of the screen-pattern strip to remove fine stripes; the overlaps made new stripes; reverted |
| `5b612637` | Anything else interesting to add? | Ten ideas, no edit (travelling waves, photon-by-photon buildup, nodal lines, a path-difference probe, a phasor inset, the sinc² envelope, N slits, which-path toggle, white light, a ghost of the last pattern) |
| `f1b46ac1` | Yes. Do all of these things | One `<look>`, then **stopped by the user after 268 s** |
| `9b24fc5c` | Don't go that ambitious, you've been thinking for a while | Applied v14 in 26 s: a `wave phase` accumulator; the incident wave and crests travel. **With a bug** (below) |
| `d58b2e12` | What task took so much thinking before? | Guessed (it can't see its earlier reasoning): working out ten ideas in detail, and the strip try-and-revert. Then found its own bug: bare `opacity=` on the stroke-only crest paths became `fill.opacity`, not `appearance.opacity`, so the fade does nothing |
| `ab16f49e` | What seems odd about the API or its use? What would make you think less, understand more and save tokens? | Prose (below) |

The edit with the bug (`9b24fc5c`): each of `#AN`, `#AO`, `#J5`, `#J6` got
`opacity="{= …}"` beside its `d`. All four repeat the same `r`, `h`, `th` computation.

### Checked after the session

- **`arc()` is in the core prompt** (`src-ui/model/manifest.ts:725`, beside `line()`),
  yet the agent sampled arcs with `points(cos, sin)`. So the prompt's problem is
  where things are, not what's missing (`AF-18`).
- **Gradients are two-stop only** (`Gradient` facet, `facet.rs:243`: `start`, `end`).
  Nothing fills a shape by a function, hence the 205-cell strip. (`AF-30`)
- **`std:slider` already has a `unit` port** (`std/slider.xml`, `signal="{= $level *
  $unit}"`); the interference page's sliders don't use it. (`AF-31`)
- **No dry run exists** for edits (nothing in `iron_document` or `src-ui/model`). (`AF-34`)

## The agent's answer, verbatim

> Here's what I noticed while working in this document, ordered by how much each cost me in tokens, reasoning, or correctness.
>
> ## 1. Footguns that produced real bugs
>
> **Bare field resolution silently picked the wrong facet.** In my edit, `opacity=` on a stroke-only path resolved to `fill.opacity` because `fill` comes before `appearance` in facet order. The edit was accepted and quietly added a `fill` facet that has no visible effect. The bug only showed up on the next read. Suggestions:
> - **Refuse ambiguous bare fields.** `opacity` exists on both `fill` and `appearance`, so require the full name, as `color` already effectively does.
> - **Echo how names resolved in the edit result,** for example `#AN: opacity → fill.opacity (facet fill added)`. One line would have caught this immediately.
> - **Warn about leaves with no effect,** such as `fill.*` on a path with no fill, or `stroke.*` on a shape with zero stroke width.
>
> **The view printed two `count` attributes on one element:**
> `<group id="#AM" count="6" count.bind="…" item="0" copies="6" count="4">`
> One is `repeat.count` and the other is the child count. That's invalid XML and ambiguous. I had to reason out which was which. Use `children="4"` as the index already does. Also leave out `item="0"` on a repeat template, since it reads as an authored value.
>
> ## 2. Token noise in the view
>
> - **Unrounded derived values.** Examples: `x="180.5338660909096"`, `value="34.418181818181814"`, `h="91.23999999999998"`. Showing about 4 significant figures for derived values would save a lot over a whole document.
> - **Bound leaves print both the value and the binding.** For example: `color="#0b0b0bff" color.bind="@ink"`. For token bindings and long formulas, the value is rarely useful. Consider printing only the binding by default and giving values on request, or only when they're surprising (NaN, out of range).
> - **Live state that is never saved still appears.** The accumulator's `value`, `dt` and `next` change in every view. They're noise in diffs and in reasoning.
> - **Quantity literals are normalised in an awkward way.** `spectrum(#9z.slider.value * 0.000000001 m)` is harder to read than `* 1 nm`. Print quantities in the unit they were written in, or in a sensible prefix.
>
> ## 3. Missing primitives that forced workarounds
>
> - **A multi-stop gradient or a "fill by function" heatmap.** The screen strip is 205 rect nodes. They cost tokens to view, the seams between them cause the stripe artifacts, and I spent a turn trying and reverting a fix. Something like `gradient.stops="{= map(…)}"` or a `heatmap(xs, colors)` path or fill would make it one node with no seams.
> - **Units on sliders.** The sliders are unitless numbers labelled "µm" and "nm" by hand. The intensity formula happens to mix µm, mm and nm in a way that cancels numerically. If sliders had a `unit` (as `std:slider` does), formulas could use real quantities and the unit checker would catch mistakes.
> - **Shared per-item values in repeats.** All four crest and trough paths repeat the same `r`, `h` and `th` computation with one sign flipped. A per-item let in the template is supposedly possible, but the docs don't make this pattern obvious, so I wrote the formula four times. A short example ("compute once per item, read from each child") would help. So would a lint that flags near-duplicate bindings among siblings.
> - **I under-used `arc()`.** I sampled arcs with `points(… cos(th), … sin(th))` instead of calling `arc()`. That's partly my fault, but listing `arc` next to the other path functions in the data section would make it harder to miss.
>
> ## 4. Things that would cut thinking time
>
> - **Persistent agent notes per document.** I can't see my earlier reasoning, so each turn I re-derive things like "#A2 is crest spacing in px, the screen is at x=416, slits are centred at y=300". A small `notes` let or a hidden narrative that the agent can write to would help a lot.
> - **A diff view after edits.** Instead of re-sending the full composition, send "changed since version 13" with full views on request.
> - **Cheaper validation before committing.** A `<dry-run>` mode that returns name resolution, facet additions and binding errors without applying the edit would have caught the opacity bug for almost nothing.
> - **Cost hints for repeats.** Something like "205 copies, about N tokens per view" would push agents toward path functions sooner.
>
> ## 5. Smaller API oddities
>
> - `size` means both `font.size` (`size="26"` on text) and the `size` facet (`w`/`h`). The same bare-field ambiguity shows up there.
> - The rule "a leaf may be bound or animated, not both" is reasonable, but the error should suggest the usual fix: animate a let and bind to it.
> - The system prompt is long and mostly well structured. The rules that matter most (bare-field resolution, `appearance` vs `fill` opacity) are buried mid-paragraph. A short "common mistakes" list at the top would get more value per token.
>
> ---
>
> The opacity bug from my last edit is still in the document (`fill.opacity` on #AN, #AO, #J5 and #J6). Let me know if you want me to fix it.
