# 2026-11-25: two circuit boards, then "what is strange or inefficient?"

From the bridge log, `.agents/agent-logs/2026-11-25.jsonl` (turns `a917d450`,
`2dc33a9c` stopped, `00331cd7`). Transport `claude:local:opus` (the Claude CLI
adapter). Recommendations drawn from it: `AF-3` (more evidence), `AF-9`–`AF-17` in
[`recommendations.md`](recommendations.md).

## What happened

| Turn | User asked | Outcome |
|---|---|---|
| `a917d450` | Make 2D diagrams of two circuit boards (photo attached) in main, with functional electronic ports | Applied (v3, 156 s): an SMP breakout board (16 SMP jacks, an ERM8 edge connector) and a coax-block adapter (8 sockets, an ERF8), each a library definition placed as a linked instance; every jack, socket and edge pin an `electrical` port; each trace two hand-written equations (equal voltage, currents sum to zero); theme tokens `pcb`, `silk`, `gold`, `housing`, `standoff`. Not wired or solved |
| `2dc33a9c` | (typo'd first try of the next question) | Stopped |
| `00331cd7` | What strikes you as strange or inefficient about this app's harness? I'm developing this app for scientific design, explanation, and modeling | Prose (below), 47 s |

### Checked after the session

- **History truncation is real.** The model's call for `00331cd7` carried the
  previous assistant message cut at exactly 8,000 characters, ending
  `rhs="0`, followed directly by the next user message. The cut is
  `src-ui/model/conversation.ts:34` (`boundedHistory`: each message
  `slice(0, Math.min(8000, remaining))`, 48,000 in all, last 12 messages). (`AF-9`)
- **The email was not sent by Iron.** No email address appears in the logged call;
  Iron's prompt and history do not contain one. It came from the Claude CLI's own
  context for a subscription login. (`AF-17`)

## The agent's answer, verbatim

> Here's what stood out to me, roughly from most to least costly. I'm judging from this one view and its rules, so some of these may be deliberate trade-offs.
>
> ## 1. The view is very large, and most of it repeats
>
> - **The model is printed twice.** Every entity appears in `<model-view>` and again under `<model id="#m">` in the document. The second copy adds bindings, but the ports, signals and args are the same.
> - **Linked instances show all their derived ports.** Each of the 13 `std:plot` instances lists 33 ports, written out in full twice. Their bindings are boilerplate like `#91/7j.port.signal = #91/7X.let.value + …`. That's roughly 850 lines saying "this plot uses the plot definition." Showing only the args that differ from the definition's defaults, and the outputs someone reads, would cut most of it.
> - **Every request gets the whole document.** This request was a question about the harness, and it still carried every composition, the Lorenz accumulators and all 31 hand-written spectrum bands. The `elided` / `count=` mechanism exists but isn't used to scope the view to the request. A relevance filter would save a lot of tokens:
>   - the target composition in full;
>   - other compositions as one-line summaries;
>   - `<look expand>` on demand.
> - **Float noise is printed verbatim.** Examples include `spectrum(0.00000039500000000000003 m)` and `x="331.9292514938022"`. Rounding shown values, while keeping exact stored values, would help.
>
> ## 2. The markup has real ambiguities
>
> - **`count` collides.** In `<group id="#AG" … count="2" count.bind="…" copies="2" count="1">`, `count` means both `repeat.count` and "number of children." A reader can't tell which `count` is which without guessing.
> - **Bare field names depend on facet order.** On paths you see `opacity="0"`, `width="2"`, `end="1"`, `mode="individually"`, and their meaning depends on which facet comes first.
>   - `opacity="0"` on a stroked path looks like "invisible" but means fill opacity.
>   - That's easy to misread and easy to write wrong.
>   - Printing fully qualified names in the view, while still accepting bare names in edits, would remove a class of errors.
> - **Geometry is opaque.** `d="16 contours, 48 anchors"` tells me nothing about whether the traces actually go where I intended. The only check is a screenshot.
>
> ## 3. The conversation history is malformed
>
> The previous assistant turn's edit is cut off mid-attribute (`rhs="0USER`), and the next user message is spliced onto it.
> - The document is at version 9 with both boards present, so the full edit presumably applied.
> - The history shows a broken edit, though, and a model that imitates its own history will learn to emit broken edits.
> - If edits are truncated to save tokens, replace them with an explicit marker, such as `<edit … applied="v9" elided/>`.
>
> Related: the protocol has the assistant write its summary *before* the edit runs. That turn said "Both boards are now in main" without knowing the edit would succeed. Letting the prose follow the apply result, or having the harness append "applied / failed" to the stored turn, would make the history trustworthy.
>
> ## 4. Problems are buried
>
> - **The Lorenz composition is broken.** The accumulators fail with `at takes a series, got number`, and both plots there are failing. The errors only appear as `problem=` attributes deep in the tree.
> - **A top-of-view digest would surface these.** For example: "3 failing nodes: #Cx, #Cy, #Cz (same cause)." Each problem would then get noticed and fixed instead of carried along silently.
> - **Solver residuals are shown as values.** Ground reads `-107 yV`, the probe current `71 zA`, the RC ground `-8.9 zV`. Snapping values within solver tolerance to 0 would read more cleanly, especially in a tool meant for explanation.
> - **Compound units aren't simplified.** The thermal link's resistance shows as `s3*K/m2*kg` instead of `K/W`.
>
> ## 5. The modelling primitives are thin for real hardware
>
> The two boards expose this clearly.
> - **Ideal wires take two equations each.** The SMP board needs 32 port_specs and 32 hand-written equations to say "these 16 pairs are each shorted." A built-in `short`/net-tie, or a mapping table such as `S1↔E8, S3↔E7…`, would replace all of that.
> - **There's no repeat for ports.** Port_specs and equations can't be generated from a list, the way template parts can with `repeat`.
> - **There are no connector or bus ports.** An ERM8/ERF8 pair is one mating event, but here it would be 16 separate connections. A multi-pin connector port with a pin map, plus a single mate between two connectors, would match how engineers think.
> - **Connector compatibility isn't checked.** The ports carry `connector="ERM8"` and `gender="male"` as free text. Nothing checks that an ERM8 mates with an ERF8, or that male meets female.
> - **A coax jack is modelled as one wire.** Real SMP is signal plus shield, so it should be at least two conductors, or a coax port kind.
> - **There's nothing above DC.** These are RF boards, yet the electrical domain solves only DC with ideal conductors. For scientific design you'd eventually want:
>   - impedance and line length on traces;
>   - a frequency-domain or S-parameter mode;
>   - or at least a way to attach those properties for later analysis.
> - **Unconnected nets have unclear semantics.** A board with no wires shows `0 V / 0 A` everywhere. I can't tell whether that's a solved result or a default value.
>
> ## 6. Plot internals leak into user content
>
> The oscillator's phase marker (#72) and the Fourier "plot point" lets compute pixel positions with `+ 54`, `- 70` and `+ 30`. Those are the plot template's private margins.
> - If the template's layout changes, those overlays silently drift.
> - The rules now say to mark points in data coordinates (`marks_x/marks_y`), which is better.
> - The plot could also expose a data→px function or anchor as an output, so overlays that genuinely need pixels have a stable contract.
>
> ## 7. Smaller things
>
> - **Repeated parts are hand-written.** The blackbody spectrum band is 31 rects that differ only by index, where the doc's own guidance calls for one repeat.
> - **Definitions can be left orphaned.** There's a `gas` definition with a pressure port that `#4M` reads by port_spec id from outside any instance. That's a pattern the rules say bindings shouldn't use.
> - **Context is injected regardless of relevance.** The harness attaches account details, such as the user's email, to a request that has nothing to do with them. Attaching context only when the request touches authorship would be safer.
>
> ## Where I'd start
>
> 1. Scope the view to the request, and collapse derived ports to "same as definition."
> 2. Fix how edits are stored in history, and record whether each one applied.
> 3. Add a problem digest at the top of the view.
> 4. Add net-ties, port repeats and multi-pin connector ports. That's the change that makes boards like yours practical to model.
