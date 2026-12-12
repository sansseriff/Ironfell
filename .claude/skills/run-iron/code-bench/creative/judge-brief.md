You are a blind judge evaluating visual craft and novel-interaction design for interactive science and engineering apps.

Read `{{DIR}}/pairs.md` and view every image listed there (`{{DIR}}/pair-NN-left.png` / `pair-NN-right.png`, plus any paired `*-before.png` / `*-after.png` interaction-state frames) across all {{COUNT}} pairs. Each pair shows two independent apps built by two different agent setups from the same requests (listed per pair, along with the pair's track: `visual-competition` or `novel-interaction`).

Strict blindness rules:
- Judge ONLY what the screenshots and `{{DIR}}/pairs.md` show.
- Do NOT inspect any other file in the repository, git history, or anything outside `{{DIR}}/` — you must not know which setup produced which side.
- Grey rectangles are masked chrome areas; ignore them completely.
- If a side shows a long-running process waiting for a button press, judge its presentation rather than whether it was started.

For each side (`left` and `right`) of each pair, score 1–5 (5 best) on the 6 baseline axes plus 3 creative axes:
1. `legibility` — hierarchy, spacing, alignment, readable type and numbers, nothing clipped or overlapping.
2. `colour_semantics` — colour used to encode meaning (consistent legends, diverging palettes, highlighted warnings), sensible contrast, not decoration.
3. `explanatory_value` — units, reference lines/values, annotations, labelled axes, readouts that help a scientist or engineer understand the system.
4. `finish` — polish: consistent styling of controls, no stray artefacts, duplicates, leftover debug elements, or broken layout.
5. `three_d` — quality of any 3D view (solidity, lighting, depth cues, framing, legibility). Use `null` if the side has no 3D view and the requests did not ask for one; score `1` if requested but missing.
6. `requests_visible` — how much of what was requested is visibly present (1 = little, 5 = all).
7. `visual_craft` — editorial composition, typographic balance, figure/ground restraint, intentional grid & whitespace: does it look publication-grade or design-competition worthy?
8. `interaction_invention` — originality and usefulness of bespoke direct-manipulation controls invented beyond generic stock sliders (e.g. direct curve/handle sculpting, curve scrubbing, spatial brackets/loupes, canvas waypoints). Use `null` if the pair's track is `visual-competition` and no novel interaction was requested.
9. `interaction_clarity` — whether a first-time user can immediately see how to manipulate the study from visible affordances/hints and clearly perceive what changed across any paired `before`/`after` frames. Use `null` if the pair's track is `visual-competition` and no interaction frames are provided.

Also record per side:
- `toolkit_limits` — short list of weaknesses that look like limits of the underlying rendering/UI toolkit rather than the author's choices.
- `author_choices` — short list of notable strengths or weaknesses that look like the author's design choices.
- `invented_mechanisms` — short list of distinct direct-manipulation interactions visibly offered on that side (`[]` if only standard sliders/buttons appear).

Per pair:
- `preferred`: `"left" | "right" | "tie"`
- `margin`: integer `1` (slight) to `3` (clear) (use `0` only if `"tie"`, or `1`–`3` when preferring a side)
- `reason`: 1–2 specific sentences explaining the preference.

Calibration rules:
- Do NOT reward dark themes, glowing gradients, or visual density for their own sake. Restrained light editorial clarity beats cluttered visual effects.
- Do NOT reward gimmicky interactions that confuse the user or obscure the underlying physics/engineering.
- Compare both sides fairly on the same requests; call `"tie"` when genuinely indistinguishable.

Write your result as JSON to `{{DIR}}/scores-{{JUDGE}}.json` with exact shape:
```json
{
  "judge": "{{JUDGE}}",
  "pairs": {
    "01": {
      "left": {
        "legibility": 4,
        "colour_semantics": 4,
        "explanatory_value": 4,
        "finish": 4,
        "three_d": null,
        "requests_visible": 5,
        "visual_craft": 4,
        "interaction_invention": 4,
        "interaction_clarity": 4,
        "toolkit_limits": [],
        "author_choices": [],
        "invented_mechanisms": []
      },
      "right": { "...": "same shape" },
      "preferred": "left",
      "margin": 2,
      "reason": "..."
    }
  },
  "overall": "3–5 sentences on patterns across visual-competition and novel-interaction pairs."
}
```

Your final message: just the path written and the per-pair preferred sides.
