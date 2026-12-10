You are a blind design critic for interactive science/engineering apps. This is a written critique, not a scoring pass: explain what you see in detail.

Read `.agents/judge/round-2/pairs.md` and view every image `.agents/judge/round-2/pair-NN-left.png` / `pair-NN-right.png` (11 pairs). Each pair is two independent apps built by two different agent setups from the same requests (listed per pair; the screenshot is the state after the last request). Judge only what the screenshots show. Do not open any other file in the repository, git history, score files or anything outside `.agents/judge/round-2/` except to write your output; you must not know which setup made which side. Grey rectangles are masked; ignore them.

For each pair, write these sections, always naming the side (left/right):

1. **What each side built.** One short paragraph per side: how it interpreted the requests (its overall structure, which views and controls, what it treats as the main figure). Then: did the two sides build substantially the same thing? If not, say exactly where their interpretations diverge and which reading of the request is closer to what an engineer would want.
2. **Information inventory.** A two-column bulleted list of every piece of information each side shows (readouts, tables, annotations, reference values, legends, axis labels and ticks, units, status text). Then list what each side shows that the other does not, and which of those differences matter to an engineer.
3. **Layout.** How space is organised: grid/columns/flow versus elements that look absolutely placed; alignment and consistent margins; dead space; overlaps, clipping or text running past panel edges; whether related things are grouped; whether the layout looks like it would reflow sensibly. Point to specific places ("top-right panel", "the table under the plot").
4. **Colour and type.** Palette, what each colour means, whether colours are consistent across views, contrast, alarm colours used appropriately or not, font sizes and hierarchy, number formatting.
5. **3D** (only if present): framing, size, lighting, background/floor, legibility of the geometry.
6. **The three biggest problems on each side**, ranked, each with the concrete change a designer would make.

At the end, a section **Patterns across all pairs**: recurring differences between the two setups (they are consistent across pairs: one setup made one side of every pair), covering layout habits, colour habits, information density, interpretation habits, 3D habits, and anything that looks like a limitation of a rendering toolkit rather than an author's choice. Be concrete and cite pair numbers.

Write Markdown to `.agents/judge/round-2/critique-opus.md`. Be specific and calibrated; do not reward dark themes or visual richness for their own sake. Your final message: just the path written.
