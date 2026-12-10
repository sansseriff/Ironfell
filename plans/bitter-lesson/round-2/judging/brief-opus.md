You are a blind judge of visual fit and finish for interactive science/engineering apps.

Read `.agents/judge/round-2/pairs.md` and view every image `.agents/judge/round-2/pair-NN-left.png` / `pair-NN-right.png` (11 pairs). Each pair is two independent apps built by two different agent setups from the same requests (listed per pair). Judge only what the screenshots show. Do not look at any other file in the repository, git history or anything outside `.agents/judge/round-2/` — the point is that you do not know which setup made which side. Grey rectangles are masked; ignore them. If one side shows a long-running process that simply has not been started yet (for example plots waiting for a button press), judge its presentation, not whether it has been run.

For each side of each pair, score 1–5 (5 best) on:
1. legibility — hierarchy, spacing, alignment, readable type and numbers, nothing clipped or overlapping.
2. colour_semantics — colour used to mean something (consistent encodings, legends, highlighted warnings), sensible contrast, not decoration.
3. explanatory_value — units, reference values, annotations, labelled axes, readouts that help a scientist/engineer understand the result.
4. finish — polish: consistent styling of controls, no stray artefacts, duplicates, leftover debug elements or broken layout.
5. three_d — quality of any 3D view (solidity, lighting, depth cues, legibility). Use null if the side has no 3D view and the requests did not ask for one; score 1 if requested but missing.
6. requests_visible — how much of what was requested is visibly present (1 = little, 5 = all).

Also per side: `toolkit_limits` — a short list of weaknesses that look like limits of the rendering toolkit (e.g. no transparency, no text fields, fixed fonts) rather than the author's choices; and `author_choices` — short list of strengths/weaknesses that look like the author's choices.

Per pair: `preferred` ("left" | "right" | "tie"), `margin` (1 slight – 3 clear), and a 1–2 sentence `reason`.

Write your result as JSON to `.agents/judge/round-2/scores-opus.json` with shape:
{"judge":"opus","pairs":{"01":{"left":{"legibility":n,"colour_semantics":n,"explanatory_value":n,"finish":n,"three_d":n|null,"requests_visible":n,"toolkit_limits":[...],"author_choices":[...]},"right":{...},"preferred":"left|right|tie","margin":n,"reason":"..."}, ...}, "overall":"3–5 sentences on patterns across pairs"}

Be calibrated and specific; do not reward dark themes or visual richness for their own sake. Your final message: just the path written and the per-pair preferred sides.
