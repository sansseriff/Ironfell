# Design capability probes (`code-bench/design-probes/`)

A deterministic, free benchmark that checks four complaints about agent-built Iron designs.
It works out whether each one comes from a **missing or undocumented public API** or from a
**layout, component or rendering bug**:

1. Draggable inputs always come out orange.
2. Agents write literal colours instead of binding semantic theme tokens, and designs do not
   switch between light and dark.
3. Agents rarely use flex layout.
4. Components do not respect the flex sizes they are given.

Everything goes through the agent's own surface: `__iron.code.run` scripts that use `iron` and
`tx`, `iron.capture` PNGs and the commit's layout report. Nothing calls a model. Blind visual
grading belongs to `../creative/` and is not done here.

## Files

| File | What it does | Cost |
|---|---|---|
| `api-surface.ts` | Reads the sources behind the agent prompt and the standard library, then prints each finding with its verdict and `file:line` evidence. Verdicts are computed from the current source, so closing a gap changes them automatically. | <1 s, no browser |
| `measure.ts` | Pure measurements: ink bounds, modal colour, the colour small text is drawn in (`textColour`), overflow, overlap, hue, contrast, and the verdict vocabulary | — |
| `design-probes.test.ts` | Tests `measure.ts` on synthetic PNGs and checks that every cited source line exists. It also calls the shipped `hexColour` that code-model scenes use, then asserts the survey matches what that call actually does. | <1 s, no browser |
| `design-smoke.ts` | Browser smoke. It builds colour, solo and nested-layout pages through the SDK, then measures them from document boxes and pixels in light and dark. Writes `report.json`, `report.md` and every capture. | Needs Vite; ~10 s at 1× or 2× (2026-12-16) |

```sh
cd .claude/skills/run-iron/code-bench/design-probes && bun test     # offline
bun .claude/skills/run-iron/code-bench/design-probes/api-surface.ts  # static survey (--json for data)
IRON_URL="http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0" \
  bun .claude/skills/run-iron/code-bench/design-probes/design-smoke.ts           # DPR=2 for 2×; --strict
```

The smoke needs a fresh document, which `new=empty` gives it, because SDK creation is
write-once by name. It switches the theme with Playwright's `emulateMedia`, which only takes
effect while Iron's appearance setting is **system** (the default in a fresh profile). Output
goes to `.agents/bench/design-probes/<stamp>@<dpr>/`. The exit code is 0 unless a probe or the
harness throws (2). With `--strict`, any `gap-*` or `bug-*` verdict exits 1.

### Verdicts

`ok` · `gap-api` (the public SDK cannot express it, or refuses it) · `gap-docs` (it works, but
the prompt and d.ts never say so) · `bug-layout` (the engine allocated the wrong box) ·
`bug-component` (the box is right, but the component draws outside it or ignores it) ·
`bug-render` (the document is right but the pixels are wrong) · `observed` (a measured fact, not
pass/fail) · `unmeasured` (the evidence was unavailable, with the reason) · `error`.

## What the smoke builds and measures

- **Design colour page.** Four rects:
  - literal `#2a78d6`
  - `fill: '@accent'`
  - `fill: { bind: '@series-2' }`
  - `@surface`/`@ink`

  Five sliders:
  - default
  - `color: '@accent'`
  - `color: '#1baf7a'`
  - track override via `tx.override(slider, 'slider', { 'slider.track_color': … })`
  - track port, `track: '#6741d9'`

  Also on the page:
  - a legend whose record entry uses `'@series-1'`
  - a code model whose scene uses `fill: '@accent'`
  - a code model fed by `createParam('@accent')`
  - a custom token made with `tx.token('brand', { light, dark })`
  - a primary button, `color: '@accent'`

  It reads the authored leaves and token values, captures in light, switches to dark, and
  captures again. Then it recolours `@accent` with `tx.token('accent', …)`, captures and undoes
  the edit, and takes a dark picture with `iron.capture(page, { theme: 'dark' })` while the app
  stays light.
- **Solo pages, short and long labels.** Each standard part sits alone in a start-aligned
  column, 110 px from the next: slider, field, button, readout and legend. The probe reports how
  far its ink runs outside its layout box, and whether the button and field labels fit their
  box or wrap inside it.
- **Nested layout pages.** Root widths of 900 and 560, each with short and long labels. Inside
  a column with `alignItems: 'stretch'`:
  - a row holding a `flexGrow: 1` control column and a fixed 240 px side column
  - the control column: slider, field, a row of three buttons
  - the side column: readout, legend, marker rect
  - a stretched `defineComponent` kernel that reads `c.size.width`
  - a code model returning `size`
  - a footer

  Boxes are read once layout has settled (`settled`: the boxes stop moving), because a layout
  change glides. Measured:
  - allocated widths against the expected widths
  - whether the slider track spans its box
  - the slider's label and readout drawn outside its box, and whether they reach the side column
  - button labels spilling into the gaps
  - whether the kernel's ink fills its box
  - whether the code model's box fills the column, and code-model overlaps
  - the change in width between 900 and 560, which should be 340
  - the commit's layout report

  A plain marker rect checks the method of summing `transform2d`/`size` leaves against spatial
  bounds. When the two disagree, the probe says so and falls back to the spatial bounds.
- **Dark pass.** Every page is captured again in dark. On every page, including the solo ones,
  it records the background and the contrast of the title, the slider's label, the readout's
  headline and the legend's labels (`textColour`: the covered core of the glyphs, not their
  antialiased edges). A part that draws nothing visible counts as 1:1, and a page where nothing
  could be measured is `unmeasured`.

## Results

| | `ok` | gap-* | bug-* | `observed` | `unmeasured` |
|---|---|---|---|---|---|
| Baseline, 15 December 2026 (1×) | 26 | 16 (9 api, 7 docs) | 16 (8 layout, 7 component, 1 render) | — | 11 |
| 16 December 2026, 1× and 2× | 82 | 0 | 0 | 5 | 0 |

Both 16 December runs pass `--strict`. The five `observed` findings are measured facts, not
verdicts: how long a capture takes to follow a theme switch, and one commit layout report per
layout page.

## What the source says today (static survey, 16 December 2026)

These come from `api-surface.ts`, not from a browser run. All 16 read `ok`; the smoke shows
the paths render.

- **Input colours.** `std:slider` draws its level in the theme's `@accent` (`#2a78d6` light,
  `#3987e5` dark), the same accent as a primary button. Its hover highlight uses the same
  `slider.color`. It takes `color`, `track` and `thumb` inputs. `std:button`, `std:field` and
  `std:clock` take `color`. Each input takes a colour or an `@token`, and without one draws the
  theme's colours. The `slider-accent` token is gone (schema 28).
- **Examples.** The prompt's idioms and catalogue examples use no literal hex colours and 22
  `@token` colours.
- **Theme tokens.** `iron.d.ts` documents `'@name'` colours and the built-in names.
  `iron.tokens()` lists every token with both colours and the theme shown.
  `tx.token(name, { light, dark })` makes or recolours one. `iron.capture` and `tx.preview` take
  `theme`. Code-model scenes accept `'@name'` colours (the model's `_ui` input carries the
  theme's token colours, so a switch reruns it). `tx.out(token)` reads its colour.
- **Flex.** `tx.stack` defaults `alignItems` to `'stretch'`, as CSS does. IDIOM 1 nests a row in
  a column, with a `flexGrow` column beside a fixed one. `createCodeModel` takes `width`,
  `height`, `flexGrow` and `alignSelf`, and its `run` reads the box it got as `ui.size`. Stacks
  take `minWidth`, `maxWidth`, `minHeight` and `maxHeight`.
- **Component boxes.** `std:slider` lays out its header (label, which wraps, and value) over
  its track inside its own box. `std:button` hugs its label, and given a width or stretched,
  wraps it inside. A component placed without a width is CSS `width: auto`, with its template
  width as a minimum.

## Working patterns for agents

Each is checked by the smoke finding named in brackets.

```ts
const tx = await iron.tx();
const page = tx.createComposition('Bench', '2d');
// A column (children stretch by default) holding a row that shares its width.
const root = tx.stack(page, { x: 40, y: 40, width: 900, padding: 16, gap: 24 });
tx.createNode(root, 'text', { content: 'Beam settings', fontSize: 20, fontWeight: 600 });  // text is '@ink' unless coloured
const row = tx.stack(root, { flexDirection: 'row', gap: 24, alignItems: 'start' });
const controls = tx.stack(row, { flexGrow: 1, gap: 24 });                                 // takes what is left
const side = tx.stack(row, { width: 240, gap: 16 });                                      // fixed
tx.place('std:slider', controls, { inputs: { label: 'Gap', level: 12, min: 0, max: 20, unit: 1 } }); // @accent [slider-default-colour]
tx.place('std:button', controls, { inputs: { label: 'Run', color: '@accent' } });                    // hugs its label [button-color-token]
tx.place('std:readout', side, { inputs: { label: 'Spread', value: 12.5, color: '@series-1' } });
tx.createCodeModel(controls, { name: 'trace', source: 'function run(i, ui) { const [w] = ui.size; /* draw 0..w */ return { size: [w, 120], scene } }' }); // [code-model-in-stack-*]
await tx.commit('bench');
const dark = await iron.capture(page.id, { theme: 'dark' });                              // [capture-theme-option]
```

- **Restyle the whole design** with one undoable edit [accent-token-edit]:
  `tx.token('accent', { light: '#0f766e', dark: '#5eead4' })` recolours every default slider,
  primary button and `@accent` fill.
- **Add a brand token** [custom-token]: `tx.token('brand', { light: '#0f766e', dark: '#5eead4' })`,
  then `fill: '@brand'` anywhere a colour goes, records included [token-in-record-input].
- **List tokens:** `iron.tokens()`.
- **Colour a code model's drawing** with `'@name'` in its scene [token-in-scene].
- **A drawing that fills a flex slot**: a code model in a stretched column reads `ui.size`
  [code-model-in-stack-*], and a component kernel reads `c.size.width` [kernel-fills-*].

## Missing capabilities

None of the gaps the 15 December baseline found remains. Where each was closed:

| Gap | Closed in |
|---|---|
| Token syntax and names in `iron.d.ts`; token examples in the idioms | `src-ui/model/code-prompt.ts` (`IRON_D_TS` COLOURS block, `IDIOMS`); `src/iron_document/src/standard.rs` `ENTRIES` |
| Token list and create in the SDK | `iron.tokens()`, `tx.token()` in `src-ui/model/code-tools.ts`; the `token` intent and `set-token` verb in `src/iron_document/src/edit.rs` |
| Theme option for `iron.capture` / `tx.preview` | `src-ui/runtime/document_client.svelte.ts` (`themedPicture`), `src-ui/runtime/preview.ts` |
| `@tokens` in code-model scenes | `hexColour` in `src-ui/model/scene.ts`; the `_ui` input in `src-ui/runtime/code_model_worker.ts` |
| Slider track and thumb ports; colour ports on button, field and clock | `src/iron_document/src/std/{slider,button,field,clock}.xml` |
| Slider label and readout inside the layout box | `slider.xml` (a stack body); `src/iron_document/src/layout.rs` lays out a component whose picture is one stack in its parent's pass (`body_of`) |
| `flexGrow` / allocated width for code models | `createCodeModel` in `code-tools.ts`; `ui.size` from the `_ui` input |
| Dark captures stayed white, and pages no panel showed kept light colours | `src/document_bridge/capture.rs` (flattens onto the page colour); `motion.rs` (a capture observes its page); `analysis.rs` (shared drawings key on token values) |

## Not covered

- Hover and drag colours are found by reading the source, not measured by pointer.
- No paid trial checks whether agents actually adopt these patterns: that is the next
  unmet check (`plans/bitter-lesson/mission.md` §B).
- Grid layout is out of scope.
- 2× runs depend on `DPR=2`, because captures cap density at 1560 px per side.
