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
| `measure.ts` | Pure measurements: ink bounds, modal colour, overflow, overlap, hue, contrast, and the verdict vocabulary | — |
| `design-probes.test.ts` | Tests `measure.ts` on synthetic PNGs and checks that every cited source line exists. It also calls the shipped `hexColour` that code-model scenes use, then asserts the survey matches what that call actually does. | <1 s, no browser |
| `design-smoke.ts` | Browser smoke. It builds colour, solo and nested-layout pages through the SDK, then measures them from document boxes and pixels in light and dark. Writes `report.json`, `report.md` and every capture. | Needs Vite; not yet timed |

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

  Four sliders:
  - default
  - `color: '@accent'`
  - `color: '#1baf7a'`
  - track override via `tx.override(slider, 'slider', { 'slider.track_color': … })`

  Also on the page:
  - a legend whose record entry uses `'@series-1'`
  - a code model whose scene uses `fill: '@accent'`
  - a code model fed by `createParam('@accent')`
  - a custom token made with `tx.createNode(palette, 'token', …)`

  It reads the authored leaves and token values, captures in light, switches to dark, and
  captures again. Then it edits the `slider-accent` token, captures and undoes the edit.
- **Solo pages, short and long labels.** Each standard part sits alone, 110 px from the next:
  slider, field, button, readout and legend. The probe reports how far its ink runs outside its
  layout box. It also compares the natural width of the button and field labels with the room
  each component gives them.
- **Nested layout pages.** Root widths of 900 and 560, each with short and long labels. Inside
  a column with `alignItems: 'stretch'`:
  - a row holding a `flexGrow: 1` control column and a fixed 240 px side column
  - the control column: slider, field, a row of three buttons
  - the side column: readout, legend, marker rect
  - a stretched `defineComponent` kernel that reads `c.size.width`
  - a code model returning `size`
  - a footer

  Measured:
  - allocated widths against the expected widths
  - whether the slider track spans its box
  - the slider label and readout drawn outside the box, and whether they reach the side column
  - button labels spilling into the gaps
  - whether the kernel's ink fills its box
  - code-model overlaps
  - the change in width between 900 and 560, which should be 340
  - the commit's layout report

  A plain marker rect checks the method of summing `transform2d`/`size` leaves against spatial
  bounds. When the two disagree, the probe says so and falls back to the spatial bounds.
- **Dark pass.** Every page is captured again in dark, recording the background and the
  contrast of the title and slider label.

## What the source says today (static survey, 15 December 2026)

These come from `api-surface.ts`, not from a browser run. The smoke shows whether the paths
actually render.

- **Orange sliders.**
  - **Default:** `std:slider` draws its level in `@slider-accent`, `#ae743e` in light and
    `#d5a06a` in dark, both orange or brown. Its hover highlight uses the same `slider.color`
    (`src/bevy_app/select.rs`).
  - **Colour input:** the slider has a `color` input, but neither slider example in the prompt
    or catalogue passes one (`gap-docs`).
  - **Track and thumb:** these have no ports (`gap-api`).
  - **Other inputs:** `std:button`, `std:field` and `std:clock` have no colour input at all
    (`gap-api`).
  - **Examples:** the prompt's examples use 16 literal hex colours, 5 of them orange
    (`#e8590c`, the idiom's colour for dragged dots), and no tokens.
- **Theme tokens.**
  - **What works:** the edit planner binds `'@name'` in `createNode`/`set` props and in
    `place` inputs. `src/iron_document/src/markup.rs` and `compose.rs` handle this.
  - **Undocumented:** `iron.d.ts` never shows that syntax or the token names (`gap-docs`).
  - **Missing:** there is no SDK read that lists tokens and no Tx call that creates one. No
    capture or preview can show the other theme, so an agent cannot check its own dark mode.
    Code-model scene colours reject `@tokens`: `hexColour('@accent')` throws, which the test
    verifies live. `tx.out(token)` throws. All of these are `gap-api`.
- **Flex usage.**
  - **What exists:** `tx.stack`, `tx.grid`, `flexGrow` and `alignSelf` are declared.
  - **What the idioms show:** two stacks and eight literal coordinates. Across the idioms and
    catalogue there are no `flexGrow` or `alignSelf` uses and no nested row-in-column
    (`gap-docs`).
  - **Default alignment:** `tx.stack` defaults `alignItems` to `'start'`, not CSS's `stretch`.
- **Flex sizing.**
  - **Code models:** a code model in a stack gets only the size its `run` returns.
    `createCodeModel` has no `flexGrow` or `alignSelf`, `layout.rs` (`Kind::Other`) never
    stretches its scene group, and `run` is never told its width (`gap-api`).
  - **Slider box:** the slider's layout box is its track only. The label is drawn 18 px above
    it and the readout to its right.
  - **Button:** the button is 120 px with a fixed label box. The smoke measures what that does.

## Working patterns for agents

These are written from the source. Each is checked by the smoke finding named in brackets, so
trust one only after that finding reads `ok` or `gap-docs`.

```ts
const tx = await iron.tx();
const page = tx.createComposition('Bench', '2d');
// A column that stretches its children, holding a row that shares its width.
const root = tx.stack(page, { x: 40, y: 40, width: 900, padding: 16, gap: 24, alignItems: 'stretch' });
tx.createNode(root, 'text', { content: 'Beam settings', fontSize: 20, fill: '@ink' });   // token, not '#111'
const row = tx.stack(root, { flexDirection: 'row', gap: 24, alignItems: 'start' });
const controls = tx.stack(row, { flexGrow: 1, gap: 32, alignItems: 'stretch' });        // takes what is left
const side = tx.stack(row, { width: 240, gap: 16 });                                       // fixed
// A slider that follows the theme's accent instead of the default orange [slider-color-token].
tx.place('std:slider', controls, { inputs: { label: 'Gap', level: 12, min: 0, max: 20, unit: 1, color: '@accent' } });
tx.place('std:readout', side, { inputs: { label: 'Spread', value: 12.5, color: '@series-1' } });
await tx.commit('bench');
```

- **Restyle every default slider at once** with one undoable edit of the document's token
  [slider-accent-token-edit]:
  `const t = (await iron.find({ type: 'token', name: 'slider-accent' }))[0]; tx.set(t.id, { 'token.light': '#2a78d6', 'token.dark': '#3987e5' })`.
- **List tokens:** `iron.find({ type: 'token', leaves: ['token.light', 'token.dark'] })`. There
  is no `iron.tokens()`.
- **Add a brand token** (undocumented) [custom-token]: after any built-in token has been used,
  `tx.createNode(paletteId, 'token', { name: 'brand', 'token.light': '#0f766e', 'token.dark': '#5eead4' })`,
  then `fill: '@brand'`.
- **A drawing that fills a flex slot** [kernel-fills-*]: a component kernel that reads its
  allocated size. A plain code model cannot do this.

  ```ts
  const spark = tx.defineComponent('Spark', { width: 200, height: 60,
    build(c) { c.kernel({ inputs: { w: c.size.width, h: c.size.height }, source: `function run({ w, h }, ui) { /* draw 0..w */ return { scene } }` }); } });
  tx.place(spark, root, { height: 60, alignSelf: 'stretch' });
  ```
- **Leave room around a slider.** Its label sits 18 px above its box and its readout to the
  right, outside the box, so a stack does not reserve space for them. Use a gap of at least
  24 px above it and keep it clear of right-hand neighbours [solo-slider-*, slider-overflow-*].
  Or turn `readout` off and use `std:readout`.
- **Code-model colours cannot name tokens.** The untested workaround feeds a param bound to a
  token in as an input: `inputs: { c: tx.createParam(page, 'accent', '@accent') }`. The model
  then converts whatever it receives [token-via-param].

## Missing capabilities and where they would go

| Gap | Source |
|---|---|
| Token syntax and names in `iron.d.ts`; token examples in the idioms instead of `#e8590c` | `src-ui/model/code-prompt.ts` (`IRON_D_TS`, `IDIOMS`); `src/iron_document/src/standard.rs` `ENTRIES` |
| Token list and create in the SDK | `src-ui/model/code-tools.ts` (no `token` case in `out()`, no Tx method); `src/iron_document/src/palette.rs` `add_ops` exists in Rust |
| Theme option for `iron.capture` / `tx.preview` | `CaptureOptions` in `src-ui/runtime/protocol.generated.ts`; `src-ui/runtime/theme.svelte.ts` owns the switch |
| `@tokens` in code-model scenes | `hexColour` in `src-ui/model/scene.ts`; scene items bind `fill.color` in `scene2dChildren`, `code-tools.ts` |
| Slider track and thumb ports; colour ports on button and field | `src/iron_document/src/std/{slider,button,field}.xml`; defaults in `facet.rs` `Slider` and `palette.rs` `BUILT_IN` |
| Slider label and readout inside the layout box | `src/iron_document/src/std/slider.xml` (label `y="-18"`, value `x="{= $T.size.w + 12}"`); `layout.rs` measures a `use` by its `size` |
| `flexGrow` / allocated width for code models | `createCodeModel` in `code-tools.ts`; `Kind::Other` in `src/iron_document/src/layout.rs`; `kernel_size` |

## Not covered

- Hover and drag colours are found by reading the source, not measured by pointer.
- No paid trial checks whether agents actually adopt these patterns.
- Grid layout is out of scope.
- 2× runs depend on `DPR=2`, because captures cap density at 1560 px per side.
