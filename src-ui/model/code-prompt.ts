/**
 * The agent's whole prompt in code mode (plans/specs/code-model-experiment.md
 * §2.5.D): the `iron` SDK's declarations, four idioms and one rule, instead
 * of the markup manifest (manifest.ts), which code mode never sends.
 * Generic primitives only: nothing here knows any domain.
 */

import { CAPTURE_DECLARATIONS, EXPLANATION_DECLARATIONS } from '../runtime/protocol.generated';
import { PRESENTATION_SIZE } from './capture-frame';
import { LIVE_EXAMPLES, LIVE_MODELS } from './live-prompt';

const [FRAME_W, FRAME_H] = PRESENTATION_SIZE;

export const IRON_D_TS = `// ---- iron.d.ts ------------------------------------------------------------
// A document is a tree of nodes with ids like "#12". A composition is a page:
// 2D (px, origin top left, y down; the person sees x 0..${FRAME_W}, y 0..${FRAME_H} at 1:1,
// the presentation frame, and nothing outside it) or 3D. Durable state changes only through tx.commit():
// one transaction, one undo step for the person (Cmd+Z). Their drags and
// clicks are undo steps too.
// COLOURS: name a theme token, '@name', for every colour, so the page reads in the light and the dark
// theme (the person switches it; nothing reruns): '@surface' backgrounds, '@ink' text, '@ink-2' and
// '@muted' secondary text, '@grid' / '@axis' rules and outlines, '@accent' what the person acts on
// (sliders, a primary button: inputs default to it), '@series-1' … '@series-8' data. They work in
// createNode / set props, place inputs (inside records too), code-model scene colours and tx.token.
// A literal '#rrggbb' is the same in both themes. iron.tokens() lists them; capture { theme } shows the other.

declare const iron: {
  help(): string;
  capabilities(): string[]; // documented SDK symbols, not hardware/backend support
  search(topic: string): string[];
  describe(name: string): string;
  examples(topic?: string): string[];
  view(id?: string | null, options?: { depth?: number; fidelity?: 'skeleton' | 'summary' | 'full'; expand?: string[]; connections?: string[] }): Promise<{ text: string; version: number }>; // document outline, default summary depth 3; expand instance ids, inspect connections by id
  explain(id: string, options?: { maxBindings?: number; maxInputs?: number; maxValue?: number }): Promise<Explanation>; // where a picked mesh/scene item/node comes from and what to edit
  layoutIssues(): Promise<Record<string, unknown> | null>;
  /** The final check, after your last edit: each 2D page (or one) captured at exactly the presentation
   *  frame [0, 0, ${FRAME_W}, ${FRAME_H}], what the person sees, with that frame's layout report. Per page:
   *  ok, problems, the image (attached), outside (what runs past an edge: by how much, each item's id,
   *  bounds, and the code model and key that draw it), clipped and overlapping texts, blank pictures.
   *  A crop or a default (content-framed) capture can look right while the page is cut off: look here. */
  verify(page?: string): Promise<{ ok: boolean; version: number; stale?: boolean; next?: string; pages: { page: string; id: string; ok: boolean; problems?: string[];
    image: { name: string; mediaType: string; data: string }; frame: CaptureFrame; pixels: CapturePixels;
    outside?: { side: string; by: number; items: number; fix: string; examples: { id: string; text?: string; bounds: [number, number, number, number] | null; model?: string; key?: string }[] }[];
    clippedTexts?: unknown[]; overlappingTexts?: unknown[]; largestEmpty?: { rect: number[]; share: number } }[] }>;
  scene3d(comp: string): Promise<MeshInfo[]>; // evaluated meshes, not camera visibility
  lookAt(position: Vec3, target: Vec3, up?: Vec3): Vec3; // XYZ radians for tx.camera's rotation; default +Y up, camera faces -Z
  visibility(view: CameraView, target: string, options?: { grid?: number; near?: number }): Promise<Visibility>; // mesh id; geometric samples, NOT raster visibility. grid 1..8 per axis (4 default), near 0.1. Confirm with capture, especially for transparent or thin meshes.
  project(view: CameraView, point: Vec3): Promise<Vec3>; // [x,y,positive axial depth], top-left origin
  unproject(view: CameraView, pixel: [number, number], depth: number): Promise<Vec3>;
  pick(view: CameraView, pixel: [number, number]): Promise<MeshHit[]>; // geometric hits, not raster visibility
  raycast(comp: string, origin: Vec3, direction: Vec3): Promise<(MeshInfo & { distance: number; point: Vec3; triangle: number })[]>; // nearest triangle per mesh, sorted, two-sided
  index(): Promise<Index>;                    // the outline (also the iron_index tool)
  library: {                                  // parts to place instead of drawing: sliders, buttons, clocks, plots, readouts… and code to import: motion between steps…
    list(): Promise<{ name: string; title: string; about: string }[]>;
    describe(name: string): Promise<string>;  // its inputs, outputs, example, AND full template/kernel source
  };
  /** Code model, feed, module and component kernel sources, read from the document each time (the node owns its source).
   *  Every read gives each source's rev: pass it to tx.editModel / tx.setCodeModel and the commit is refused
   *  if that source changed since (a person's edit, another script). Filter, map and regex the results here,
   *  then put all edits and other changes in ONE tx: preview, commit once. Diffs come back as sources. */
  source: {
    list(o?: { in?: string; name?: string; offset?: number; limit?: number }): Promise<{ version: number; total: number; next?: number; sources: SourceFile[] }>;   // in: page or definition id. 50 entries by default, max 200. Pass next as offset.
    read(id: string, range?: { from?: number; to?: number; around?: number }): Promise<{ id: string; name: string; rev: string; version: number; bytes: number;
      lines: number; from: number; to: number; more?: true; text: string }>;   // at most 200 numbered lines; around: ±20, that line marked >
    search(pattern: string | RegExp, o?: { ids?: string[]; context?: number; limit?: number }): Promise<{ version: number; total: number; truncated: boolean; matches: SourceMatch[] }>;
                                              // a string matches literally; context lines 0..5 (1), limit 1..200 (50)
  };
  runIdentity(): Promise<{ instance: string; version: number }>; // document installation and version at script start, before any edits
  contexts(): Promise<{definitions: (ContextSpec & {name:string})[]; fields: {path:string; view:boolean; options:string[]; doc:string}[]; states:string[]; tools:string[]}>; // effective rules, vocabulary and defaults
  tokens(): Promise<{ theme: 'light' | 'dark'; tokens: { name: string; light: string; dark: string; id: string | null }[] }>; // every '@name', both colours, the theme shown
  get(id: string): Promise<any>;              // one node: facets; a code model's source, status, error, data
  query(q: { in?: string; type?: string; name?: string; key?: string; hasMeta?: Record<string, unknown> }): Promise<any[]>;
                                              // nodes, and code models' scene items (type 'scene': id, model, key, meta, bounds)
  /** Run a program beside the document and ask what it does, at any inputs, with nothing committed: a node's (its inputs as they are, and
   *  what you give), or a text. Test every step of a walkthrough in one script: const t = await iron.trial(id);
   *  for (let at = 0; at <= t.outputs.last; at++) { t.set({ at }); if (t.shapes['box' + id].fill !== t.color('@series-1')) ... } */
  trial(what: NodeRef | { source: string }, o?: { inputs?: Record<string, any>; modules?: Record<string, string> }): Promise<Trial>;  // modules: library code to try with it, by name
  sceneItems(model?: string): Promise<{ id: string; group: string; composition: string; model: string | null; models: string[]; key: string; kind: string; meta?: any; bounds: [number, number, number, number] | null; drag: boolean }[]>;
  humanDelta(): Promise<HumanDelta>;          // what the person did since your last turn (also iron_human_delta)
  tree(scope?: string, o?: ReadOptions): Promise<TreeNode & { truncated: boolean; total: number }>;  // a subtree; at most 500 nodes
  find(q: { in?: string; type?: string; name?: string; def?: string } & ReadOptions): Promise<TreeNode[]>;
  connections(id: string): Promise<any>;      // what drives a node, what it drives, why each leaf has its value
  inRect(comp: string, rect: [number, number, number, number]): Promise<{ id: string; bounds: [number, number, number, number]; sceneItem?: string }[]>;
  near(comp: string, point: [number, number], radius: number): Promise<{ id: string; bounds: [number, number, number, number]; sceneItem?: string }[]>;
  atPoint(comp: string, point: [number, number]): Promise<{ id: string; bounds: [number, number, number, number]; sceneItem?: string }[]>; // items whose bounds hold a composition point
  /** A content picture of a 2D or 3D composition or camera (name or id), attached to this run's result
   *  like a preview's, with frame: how its pixels map to the composition. A 2D one frames its content
   *  (padded) unless cropped, which is not what the person sees: frame.presentation says whether it
   *  matches the presentation frame and what content runs past it. Finish with iron.verify(). Pixel → source:
   *  const { frame } = await iron.capture('main'); await iron.atPoint(frame.composition, iron.fromPixel(frame, [x + 0.5, y + 0.5]))
   *  2D only, to look closer: { region: [x0, y0, x1, y1] } crops exactly that (composition px), { panel: 'viewer' }
   *  what that panel shows of it now; density = PNG px per composition px (default 1, a panel's screen px).
   *  { theme: 'dark' } (or 'light') pictures it in that theme from a throwaway copy: check both before finishing.
   *  No overlays either way. Over 1568 px a side, or a bad region, is refused: crop smaller or lower density. */
  narrative(name: NodeRef): Promise<{ id: string; name: string; line: string | null; markdown: string; steps: { step: number; id: string; words: string; changes: string; errors?: string[] }[]; changes: { what: string; to: string; steps: [number, number] }[] }>;   // errors: what it speaks of is gone, or can't be set any more
  capture(source: string, options?: CaptureOptions): Promise<{ version: number; node?: string; frame?: CaptureFrame; pixels: CapturePixels; image: { name: string; mediaType: string; data: string } }>;
  fromPixel(frame: CaptureFrame, pixel: [number, number]): [number, number]; // capture px → composition px (2D frames only)
  toPixel(frame: CaptureFrame, point: [number, number]): [number, number];   // composition px → capture px (2D frames only)
  bounds(ids: string[]): Promise<Record<string, [number, number, number, number] | null>>;   // composition px
  tx(): Promise<Tx>;
  undo(): Promise<{ ok: boolean; error?: string; timedOut?: boolean; stale?: boolean }>; // undo the newest step (the person's or yours) and await affected models. If stale or timedOut, the undo landed; reread before observing geometry, never repeat it
  log(...a: unknown[]): void;                 // console.log works too
};

type Vec3 = [number, number, number];
${((docs: Partial<Record<keyof typeof CAPTURE_DECLARATIONS, string>>) =>
  Object.entries(CAPTURE_DECLARATIONS)
    .map(([name, decl]) => (docs[name as keyof typeof CAPTURE_DECLARATIONS] ?? '') + decl)
    .join('\n'))({
  CaptureFrame: [
    "/** How a capture's pixels map to its composition. pixel 'corner': coordinates run from the PNG's top-left",
    " *  corner, x right, y down; integers are pixel edges, so pixel column i, row j has its centre at [i + 0.5, j + 0.5].",
    " *  2D: composition point = origin + pixel / density (exact: the transform the picture was drawn with).",
    " *  3D: size and camera only; its pixels are rays (iron.pick), not composition points. */\n",
  ].join('\n'),
  CapturePixels: [
    "/** Flattened PNG RGB at top left, fraction transparent before flattening, fraction unlike",
    " *  the corner and their pixel bounds. Uniform may mean an empty view or a solid fill. */\n",
  ].join('\n'),
})}
interface PreviewShot { ok: boolean; image?: { name: string; mediaType: string; data: string }; frame?: CaptureFrame; pixels?: CapturePixels; errors?: string[]; layout?: unknown }
interface CameraView { comp: string; camera: string; viewport: [number, number] } // authored camera id, viewport width and height in CSS px
interface MeshInfo { id: string; parent: string | null; asset: string; world: number[]; min: Vec3; max: Vec3 } // world: X,Y,Z axes then translation; world-space box
interface MeshHit extends MeshInfo { distance: number; point: Vec3; triangle: number }
interface Visibility {
  target: string; evidence: 'geometric-samples'; near: number;
  status: 'outside-frame' | 'no-sample-hits' | 'occluded' | 'nearest'; reason?: 'behind-near-plane' | 'off-screen';
  screen: [number, number, number, number] | null; inFrame: [number, number, number, number] | null;
  nearClipped: boolean; depth: [number, number] | null;
  counts: { samples: number; nearest: number; occluded: number; miss: number };
  occluders: { id: string; samples: number }[];
  samples: { pixel: [number, number]; hit: 'nearest' | 'occluded' | 'miss'; depth?: number; by?: string[]; tied?: string[] }[];
}
${EXPLANATION_DECLARATIONS}
interface ReadOptions {
  depth?: number;                             // levels below the scope (all by default)
  leaves?: boolean | string[];                // written leaves: all, or 'facet' / 'facet.field' names ('-x' leaves one out)
  includeBounds?: boolean; includeDerived?: boolean; limit?: number;
}
interface ModelInput {
  name: string;
  kind: 'source' | 'computed' | 'instance' | 'time';
  source?: { id: string; type: string; leaf: string; use?: string; uses?: string[]; scale?: number; offset?: number; unit?: string; inputUnit?: string };
  owner?: { id: string; type: string; def?: string; use?: string; uses?: string[] };
  reads: { id: string; leaf: string }[];
  depends?: { id: string; leaf: string }[];
}
type NodeOwner =
  | { kind: 'item'; of: string; derived: boolean; item: string; key: string; template?: string; model?: string; models?: string[] }
  | { kind: 'part'; of: string; derived: boolean; part: string; name?: string; def?: string; use?: string; uses?: string[] };
interface TreeNode {
  owners: NodeOwner[]; inputs: ModelInput[]; sceneModels: string[]; sceneOf?: string; // innermost owner first; only source names an editable input

  id: string; type: string; name: string; page: string | null; childCount: number;
  leaves: Record<string, { authored: unknown; resolved: unknown; error?: string }>;   // authored is { bind } for a formula, error why it has no value
  bounds: [number, number, number, number] | null;
  parent: TreeNode | null; children: TreeNode[];
  value(leaf: string): unknown; findAll(pred: (n: TreeNode) => boolean): TreeNode[]; find(pred: (n: TreeNode) => boolean): TreeNode | null;
  outline(): string;                          // one line per node: print this rather than JSON
}

interface Index {
  version: number;
  compositions: { id: string; name: string; dims: '2d' | '3d'; children: number }[];
  clocks: { id: string; name: string; seconds: number }[];
  params: { id: string; name: string; value: unknown }[];
  sliders: { id: string; name: string; value: number; min: number; max: number }[];   // native and placed std:slider
  placed: { id: string; def: string; name: string; entity: string; inputs: Record<string, unknown> }[];   // other placed parts
  overrides: { id: string; name: string; entries: Record<string, Record<string, number>> }[];
  codeModels: { id: string; name: string; composition: string; inputs: ModelInput[]; status: 'ready' | 'error' | 'pending' | 'idle'; error?: string; dataKeys: string[]; sceneItems: number }[];
  narratives: { id: string; name: string; blocks: number }[];
  otherNodes: { id: string; type: string; name?: string; parent: string }[];   // text, shapes, buttons, annotations…
  selection: string[];
}

interface Trial {                // it throws what the program throws
  outputs: Record<string, any>;
  shapes: Record<string, { kind: string; opacity: number; [property: string]: any }>;  // by key, in the program's own words: x, y (a circle's is its middle), width, r, fill '#rrggbbaa', content, d
  set(inputs: Record<string, any>): Trial;
  act(action: string, args?: Record<string, any>): Record<string, any>;   // what it writes, which its inputs then have
  tick(seconds?: number): Trial;   // time for ui.tick, 1/60 s
  color(c: string): string;        // '@series-1' as shapes have it
}

interface SourceFile {
  id: string; name: string; kind: 'model' | 'feed' | 'kernel' | 'module'; rev: string; lines: number; bytes: number; status?: string; error?: string;
  // A kernel's definition: editing it changes every placed instance (an instance's own inputs: tx.set / tx.override).
  owner: { kind: 'page'; composition: string | null } | { kind: 'definition'; definition: string; name: string; imported?: string };
  editable: boolean; why?: string;          // imported std: kernels are read-only: tx.fork the definition first
}
interface SourceMatch { id: string; name: string; rev: string; line: number; column: number; match: string; text: string }   // text: numbered context, match line marked >
interface SourceDiff { id: string; name: string; rev: string; diff: string }   // rev after the edit; diff: '@@ line N' with - / + lines

interface HumanDelta {
  paramChanges: { id: string; name: string; before: unknown; after: unknown }[];  // sliders and params
  overrideChanges: { id: string; name: string; entries: Record<string, { before: unknown; after: unknown }> }[];  // drags
  // Scene items they deleted: Iron no longer draws that key (it is in the scene group's repeat.omit; set it
  // to [] to bring them back). Your model still computes them: drop them from data too if they matter.
  deletedItems: { group: string; model: string | null; models: string[]; key: string; restored: boolean }[];
  // Shapes they drew (redlines, notes): instructions to you, not part of the design. target: the key of
  // the scene item the mark is centred on (or null); covers: every item under it, nearest the centre first.
  annotations: Annotation[];
  outstanding: Annotation[];  // marks from earlier turns still on the page: act on them if not done, then delete them
  deleted: { id: string; type: string }[];
  selection: string[];
}

interface Annotation { id: string; type: 'path' | 'rect' | 'ellipse' | 'text'; bounds: [number, number, number, number]; stroke?: any; content?: string;
  target: string | null; covers: { id: string; model: string | null; models: string[]; key: string; kind: string; meta?: any }[] }

type NodeRef = Ref | string;   // a Ref from this tx, or an id "#12"
interface Ref { id?: string; out(name?: string): Out }  // id is set by commit(); out: a placed part's output, a model's data field, a param's value
interface Out { readonly formula: string }               // a live value, used as an input
type Padding = number | [number, number] | [number, number, number, number];
type Align = 'flex-start' | 'start' | 'center' | 'flex-end' | 'end' | 'stretch';
type Justify = 'flex-start' | 'start' | 'center' | 'flex-end' | 'end' | 'space-between';
// Per-element CSS/SVG properties (no cascade; kebab-case spellings like 'font-size' and 'align-items' work too).
interface LayoutItem { flexGrow?: number; alignSelf?: Align | 'auto'; position?: 'absolute'; gridColumn?: number | string; gridRow?: number | string; slot?: string }
interface BoxOpts extends LayoutItem { x?: number; y?: number; width?: number; height?: number; name?: string }
interface StackOpts extends BoxOpts { gap?: number; padding?: Padding; alignItems?: Align; justifyContent?: Justify; minWidth?: number; maxWidth?: number; minHeight?: number; maxHeight?: number }
// 3D positions and scales use XYZ triples. Rotations use intrinsic XYZ radians.
type PlacementOpts = Omit<BoxOpts, 'position'> & ({ position?: 'absolute' } | { position?: Vec3; rotation?: Vec3; scale?: Vec3 });
interface ComponentSpec {
  dims?: '2d' | '3d';
  width?: number; height?: number;
  inputs?: Record<string, { type?: string; default: unknown } | number | string | boolean>;
  outputs?: Record<string, string>;
  kernel?: string;                // a code model's source (see CODE MODELS); an output port takes the model's output of its name
  slots?: string[];               // named slot groups ('default', 'header'…) that receive authored children of each placed instance
  build?: (c: { root: Ref; in(name: string): Out; size: { width: Out; height: Out }; stack: any; grid: any; slot(parentOrName?: Ref | string, name?: string): Ref;
    // Builds one reactive template. The callback runs once. key is an optional Iron formula such as "t => t.id".
    repeat(parent: Ref, each: Out, build: (row: Ref, item: Out, index: Out) => void, options?: {name?: string; key?: string}): Ref;
    // In 3D, e.g. c.mesh(c.root, { asset: 'cube', position: [c.in('distance'), 0, 0], fill: '#128fd8' })
    mesh(parent: Ref, props: Record<string, unknown>): Ref; line3(parent: Ref, props: Record<string, unknown>): Ref;
    light(parent: Ref, props: Record<string, unknown>): Ref; // same props as createNode(parent, 'light', ...)
    group(parent: Ref, props?: Record<string, unknown>): Ref;
    node(parent: Ref, type: string, props?: Record<string, unknown>): Ref; place(def: string | Ref, parent: Ref, o?: PlacementOpts & { inputs?: Record<string, unknown> }): Ref;
    kernel(o: { name?: string; inputs?: Record<string, NodeRef | Out>; source: string; draw?: boolean }): Ref; output(name: string, value: Out): void }) => void;
}

interface ContextSpec {
  extends?: string; // built-in e.g. 'std:free-2d'
  for?: string; // container selector e.g. 'type:group layout.mode=stack_x'
  rules: ({match:string} & Record<string,string|number>)[]; // ordered, e.g. {match:'view','palette.tools':'select pen','keys.tools':'v:select p:pen'}
}
interface Tx {
  // Creation is write-once: create*, place and createNode with the name a node in the same parent already
  // has (same type; for place, the same part) are refused with that node's id, so re-running an old script
  // can neither stack copies nor undo what the person changed since. To change what exists, read it and
  // patch it: set, setCodeModel, delete. Give each node you make a stable name.
  /** Replace this document's rules by name. Use context.name on a container or setViewContext for a whole page. */
  defineContext(name: string, spec: ContextSpec): void;
  setViewContext(page: NodeRef, name: string): void;
  createComposition(name: string, dims?: '2d' | '3d'): Ref;
  /** names: values that mean something, by name: { names: { melting: 1687 } }. A narrative sets the param to them by that name.
   *  pace: how many of its units a second a narrative takes it through, evenly; else a step takes a moment. */
  createParam(parent: NodeRef, name: string, value: number | string | boolean, o?: { names?: Record<string, number | string>; pace?: number }): Ref;
  /** A text beside the pages that plays them as it is read (see NARRATIVES). It can speak of what this same transaction makes, by name. */
  createNarrative(name: string, markdown: string): Ref;
  setNarrative(narrative: NodeRef, markdown: string): void;   // replaces its words: change iron.narrative(name).markdown and pass it back, with the ids of the steps in it (NARRATIVES); refused if you have not read it since your last commit, or it changed since
  /** A record of manual adjustments: { [itemKey]: { [field]: number } }, written by drags; starts {}. */
  createOverrides(parent: NodeRef, name?: string): Ref;
  /** A thing with a name and settings of its own (typed ports, optional kernel, child parts, slots), placed once or many times with tx.place. What a page is made of: see PARTS. */
  defineComponent(name: string, spec: ComponentSpec): Ref;
  /** Code in the document's library, an ES module: export const snell = (...) => ...; Every model, kernel and feed can
   *  import { snell } from 'optics'. It is not run or drawn by itself. Read and edit it as any source (iron.source, tx.editModel). */
  createModule(name: string, source: string): Ref;
  /** Copy a library or placed part into the document's library under name so you can edit its template or kernel.
   *  Forking a placed instance rebinds it to the copy while keeping its ports, overrides, pan/zoom and undo. */
  fork(part: string | Ref, name: string): Ref;
  /** Make a theme token, or recolour one the document has: '@name' then reads light or dark as the theme shown. Before its first use. */
  token(name: string, o: { light: string; dark: string }): void;
  /** Place a library or defined component (std:slider, std:plot, or a Ref/name from defineComponent).
   *  Without width it is CSS's width: auto: its own width, or its stack's when that stretches (the default) or
   *  flexGrow gives it room; a width fixes it. Sliders, fields and buttons draw their label inside their box.
   *  std:plot_panel fixes the data rectangle to the given box, with labels outside. Link stacked panels using the same xs, x_min and x_max.
   *  std:plot accepts open Recharts-style children placed inside it: std:plot_area (fill-between band), std:plot_line, std:plot_axis, std:plot_legend, std:plot_grid.
   *  std:clock is headless by default (pass show: true for a Play/Pause button, or wire a std:button to its playing input).
   *  overrides: per-instance overrides of a child part's port, e.g. { s2: { R: 2200 } }. Returns a Ref whose .out(port) reads its outputs. */
  place(def: string | Ref, parent: NodeRef, o?: PlacementOpts & { inputs?: Record<string, unknown>; overrides?: Record<string, Record<string, unknown>> }): Ref;
  /** Override a child part's input port (or template leaf) on one placed instance without touching the definition or other instances. */
  override(of: NodeRef, part: string, props: Record<string, unknown>): void;
  /** Lay parts out with flexbox (row or column) or CSS grid: children are placed in order, gap apart,
   *  ignoring their x, y. alignItems defaults to 'stretch', as in CSS. Give a container width and a child
   *  flexGrow: 1 to share the room left; nest a row in a column for side-by-side panels. */
  stack(parent: NodeRef, o?: StackOpts & { flexDirection?: 'row' | 'column' }): Ref;
  grid(parent: NodeRef, o: StackOpts & { gridTemplateColumns: number | string; gridTemplateRows?: string; rowGap?: number }): Ref;
  out(node: NodeRef, name?: string): Out;     // a live value of an existing node, as ref.out(name)
  /** A reactive JavaScript model drawn in parent's composition (see CODE MODELS). Inputs: params, sliders, overrides, or other code models (their data).
   *  In a stack it is a box like any other: width / height fix it, flexGrow / alignSelf size it, else the size it returns; ui.size() is what it got. */
  createCodeModel(parent: NodeRef, o: BoxOpts & { name: string; inputs?: Record<string, NodeRef | Out>; source: string }): Ref;
  /** A simulation of many numbers that runs by itself, beside the page and never waited for: 100,000 particles, a live field.
   *  source: defineFeed((inputs) => { const xy = new Float32Array(200000); return (dt) => { step(xy, dt, inputs.gravity()); return { xy }; }; })
   *  The setup runs once and keeps its state in plain variables; inputs are signals. The inner function makes the next frame each time
   *  the last was shown (dt in seconds, 0.1 at most); return nothing to rest until an input changes. Its outputs are read as feed.out('xy'):
   *  by a model's input, or drawn straight by createPoints.
   *  Undo brings back inputs, never frames, and a recording cannot repeat it: what must replay, or can be computed from a clock,
   *  is a model with ui.tick. Not drawn by itself. A commit and a picture wait for its first frame, or why there is none, and for no later one:
   *  how it stands after another edit, iron.get(id) says. Its source is read and edited as a code model's (iron.source, tx.editModel,
   *  tx.setCodeModel), which starts it anew. Web app only. */
  createFeed(parent: NodeRef, o: { name: string; inputs?: Record<string, NodeRef | Out>; source: string }): Ref;
  /** Up to 1,000,000 dots from an output that is a Float32Array of XY pairs (a feed's, or a model's), with no program in between. */
  createPoints(parent: NodeRef, o: { name: string; xy: Out; diameter?: number; color?: string; opacity?: number; x?: number; y?: number }): Ref;
  setCodeModel(id: NodeRef, o: { source?: string; inputs?: Record<string, NodeRef | Out>; rev?: string }): void;   // replacing a source: pass its rev
  editModel(id: string, old: string, replacement: string, o?: { rev?: string }): void; // unique literal match at commit, sequential edits; don't mix with source replacement
  setParam(id: NodeRef, value: number | string | boolean): void;   // a param, or a placed std:slider's level
  setOverrides(id: NodeRef, entries: Record<string, Record<string, number>>): void;  // replace all entries as a constant record (any safe item key, drags keep committing; {} clears)
  /** Show a 3D composition inside a 2D one (480 × 360 unless given). It frames its content on a
   *  plain background, lit; view picks the camera the person orbits from (default 'iso'). */
  // A 3D view on a page: set(it, { 'affords.style': 'select: open' }) lets a plain drag orbit it or pull its solids' drags;
  // without it a drag moves the frame, and a double-click goes in.
  embed(parent: NodeRef, source: NodeRef, o?: PlacementOpts & { view?: 'iso' | 'front' | 'side' | 'top'; camera?: NodeRef }): Ref;
  camera(parent: NodeRef, options: { name: string; position: Vec3; rotation?: Vec3; fov?: number; aspect?: number }): Ref; // 3D, looks down -Z, Euler XYZ and vertical fov in radians; pass to embed instead of view
  // Primitives (rect, ellipse, path, text, group…) using CSS/SVG props: x, y, width, height, fill, stroke,
  // strokeWidth, strokeDasharray, opacity, borderRadius, content, fontSize, fontWeight, fontFamily, textAlign,
  // textAnchor, dominantBaseline, gap, padding, flexDirection, alignItems, justifyContent, flexGrow, alignSelf, position, gridColumn, gridRow.
  // Text without a fill is '@ink', so it reads in both themes. Its x, y is its top left, or the point that
  // textAnchor 'middle' | 'end' and dominantBaseline 'middle' | 'capitals' | 'alphabetic' name: never measure a text to centre it.
  // createNode and component builder node props accept 'affords.style'. Use 'select: inert' for
  // click-through decoration, 'select: through' for a container whose children are targets,
  // 'drag: none; edit: none' for selectable fixed artwork. 'select: none' still allows control input.
  // 3D starter: const page = tx.createComposition('Stage','3d'); tx.set(page,{ground:'shadow'}); tx.createNode(page,'mesh',{asset:'cube',fill:'#128fd8'});
  // Default key casts shadows. Replace key and fill with up to 8 lights, e.g. tx.createNode(page,'light',{kind:'spot',position:[2,4,3],rotation:iron.lookAt([2,4,3],[0,0,0]),color:'#fff1dc',intensity:18,range:12,cone:.6,shadow:true}).
  // Local -Z, cone half-angle in radians. One sun or spot can cast shadows. Point lights cannot.
  // Bind visible for a lamp switch. All lights hidden leaves only sky and ground fill. Removing the last light (including via when) restores the default key and fill.
  createNode(parent: NodeRef, type: string, props?: Record<string, unknown>): Ref;
  set(id: NodeRef, props: Record<string, unknown>): void;   // a placed part: its inputs and box by name, set(part, { level: 47, width: 300 })
  delete(id: NodeRef): void;                  // deletes the subtree (a person's annotation, a code model…)
  reparent(id: NodeRef, parent: NodeRef): void;
  plan(): Promise<{ ok: boolean; version: number; verbs?: string[]; operations?: number; errors?: unknown[]; sources?: SourceDiff[] }>; // plan only, no mutation or execution; pass version to commit to reject intervening edits
  /** Look before you commit: this tx applied to a throwaway copy of the document (as of version), code models run,
   *  and a picture of a 2D or 3D composition or camera (id, name, or a Ref this tx makes). The document, the person's undo
   *  and this tx are unchanged: commit it (with version to reject intervening edits) or change it and preview again.
   *  iron_run attaches the image. Width and height set the 2D layout report viewport, not the PNG dimensions. */
  preview(o: { composition: NodeRef; theme?: 'light' | 'dark'; width?: number; height?: number }): Promise<PreviewShot & { version?: number; sources?: SourceDiff[] }>;
  // 1–8 ordered compositions or cameras, including refs made in this transaction. One isolated copy.
  // narrative and step: as its reader sees the page once that many of its steps were read (0: before the first).
  // An empty transaction pictures what is committed: (await iron.tx()).preview({ shots: [{ source: 'springs', narrative: 'why it slips', step: 2 }] }).
  // Region and density are 2D only. Successful images survive individual failures. Running clocks may advance.
  preview(o: { shots: { source: NodeRef; region?: [number,number,number,number]; density?: number; theme?: 'light' | 'dark'; narrative?: NodeRef; step?: number }[]; width?: number; height?: number }): Promise<{ ok: boolean; version?: number; shots?: PreviewShot[]; errors?: string[]; sources?: SourceDiff[] }>;
  /** Applies everything atomically. Waits for affected models. If timedOut, the edit succeeded but results may still be pending. Do not repeat the edit.
   *  version is the one your commit made. codeModels and layout were read after it, as of observedVersion: when that is
   *  greater, the person or another script edited meanwhile and these may show their edits too; your commit still succeeded.
   *  stale: the document was replaced after your commit succeeded, so nothing was observed. Do not repeat the edit.
   *  parts: a program that draws a whole page out of many params of its own. Put the page together from parts instead (PARTS), before you go on.
   *  layout, for edited 2D pages, changed visible pages and affected model pages with a problem (use iron.layoutIssues() for all pages): texts that overlap (with where), texts running past their container,
   *  what runs past the presentation frame's ${FRAME_W} × ${FRAME_H} edge, and a large empty part of it. Fix these, then iron.verify() before finishing a turn. */
  commit(label?: string, expectVersion?: number): Promise<{ ok: boolean; version: number; observedVersion?: number; errors?: string[]; stale?: boolean; timedOut?: boolean; sources?: SourceDiff[]; codeModels?: { id: string; busy: boolean; published: number | null; status: string; error?: string; sceneItems: number; dataKeys: string[] }[];
    parts?: string[];
    layout?: Record<string, { overlappingTexts: { texts: [string, string]; ids: [string, string]; at: number[] }[]; overlapCount: number;
      clippedTexts: { text: string; id: string; container: string; side: string; by: number }[]; clippedCount: number;
      pastEdge: { side: string; by: number; items: number; examples: string[] }[]; largestEmpty: { rect: number[]; share: number } | null }> }>;
}

// ---- PARTS: what a page is made of (before you write a program) ----
// A person and an agent read a page by the names of its parts, and take hold of them by these names. So a page is made of its things: what somebody would point at, speak of, move, show or hide.
// First write these nouns down, as you would tell somebody what is to be seen. Each is a part with that name, and a small program in it draws this one thing. Never one program for a whole page:
// from outside it is a single thing, and nothing it draws has a name that a text, a drag, a timeline or another program could use.
//   a component: it has settings of its own, or there are two of it. The settings stay on it, by what they mean: spring.stretch.
//     const Spring = tx.defineComponent('spring', { width: 300, height: 60, inputs: { stretch: 0, heat: 300 }, kernel: source });
//     tx.place(Spring, page, { name: 'spring', x: 200, y: 300, inputs: { heat } });            // heat: a param of the page
//   a group with its drawing in it: it has none.
//     const heater = tx.createNode(page, 'group', { name: 'heater', x: 0, y: 0, width: 400, height: 90 });
//     tx.createCodeModel(heater, { name: 'heater drawing', inputs: { heat }, source });
// Every part has x, y and opacity from the start (spring.opacity). Write no input that only says whether something is there, how strongly it is seen or where it stands.
// A param of the page is for what several things follow (a temperature, a time, a scale) or a person turns. What only one thing follows is that thing's setting.
// Code that several programs need is a module (tx.createModule). Parts lie over one another in the order they are made.
// A thing of many pieces is one part (an axis with its ticks, a formula, a hundred particles). Five to fifteen parts on a page are usual; a part can be made of parts.
// At the end read only the names of the parts and their settings: do they tell what the page shows? Can each thing your text speaks of be taken hold of by its name?

${LIVE_MODELS}
// Scene items, drawn natively by Iron in composition px (3D: mesh3d and polyline3 only). Where a type below says number,
// string or a list, a function giving one does too (a signal is one): in any field but kind and key.

type SceneItem =
  | { kind: 'circle'; key: string; cx: number; cy: number; r: number } & Paint & Interactive
  | { kind: 'ellipse'; key: string; cx: number; cy: number; rx: number; ry: number } & Paint & Interactive
  | { kind: 'rect'; key: string; x: number; y: number; width: number; height: number; rx?: number; borderRadius?: number } & Paint & Interactive
  | { kind: 'line'; key: string; x1: number; y1: number; x2: number; y2: number } & Paint & Interactive
  | { kind: 'polyline'; key: string; points: [number, number][]; closed?: boolean } & Paint & Interactive
  | { kind: 'points'; key: string; xy: Float32Array; x?: number; y?: number; diameter?: number; color?: string; opacity?: number } & Interactive   // interleaved finite XY in local px, up to 1000000 points. One selectable batch with uniform paint and union coverage.
  | { kind: 'path'; key: string; d: string; x?: number; y?: number } & Paint & Interactive   // SVG path data, offset by x, y
  | { kind: 'path'; key: string; xy: number[] | Float32Array; x?: number; y?: number } & Paint & Interactive   // points x0, y0, x1, y1…: a long curve without SVG text (NaN breaks it)
  | { kind: 'text'; key: string; x: number; y: number; content: string; fontSize?: number; fill?: string; fontWeight?: number; fontFamily?: string;   // fill: '@ink'…
      textAnchor?: 'start' | 'middle' | 'end'; textAlign?: 'left' | 'center' | 'right'; dominantBaseline?: 'hanging' | 'middle' | 'capitals' | 'alphabetic' | 'text-after-edge' } & Interactive   // capitals: the middle of its capital letters, for a label beside an icon
  | { kind: 'raster'; key: string; x: number; y: number; width?: number; height?: number; cols: number; rows: number;
      values: number[] | Float32Array; colormap?: 'viridis' | 'magma' | 'gray' | 'rdbu'; palette?: string[]; lo?: number; hi?: number } & Interactive
      // a grid drawn as one image: a lattice, a heatmap; values row by row, coloured by palette (spread lo–hi) or colormap,
      // NaN clear; up to 4096 cells a side. Never one rect per cell.
  | { kind: 'group'; key: string; x?: number; y?: number; opacity?: number; children: SceneItem[] }  // children keep their own keys
  | { kind: 'mesh3d'; key: string; shape: 'box' | 'cylinder' | 'sphere' | 'plane' | 'torus' | 'indexed'; pos: [number, number, number];
      geometry?: MeshGeometry;
      clip?: { plane: [number, number, number, number]; cap?: MeshGeometry };  // local ax+by+cz+d >= 0. Supply a section mesh for a filled cut.
      rot?: [number, number, number]; scale?: [number, number, number]; color?: string; opacity?: number; glass?: boolean; unlit?: boolean; castShadow?: boolean; // false for arrows, labels and ghosts. Still receives shadows.
      roughness?: number; metallic?: number } & Interactive  // 0..1 each (default matte 0.6 / glass 0.06, metallic 0); not with unlit
      // glass: smooth and see-through (a lens, a prism); color tints it;
      // unit primitives (box 1×1×1, cylinder axis y, diameter 1, height 1) scaled by scale; rot in radians; y up
  | { kind: 'polyline3'; key: string; points: [number, number, number][]; color?: string; opacity?: number };
      // a line through 3D points (a ray; NaN breaks it), at most 2000

type PlotAxis = { domain:[number,number]; scale?:'linear'|'log'; step?:number; count?:number; ticks?:number[]; format?:(v:number)=>string;
  minor?:boolean|string; grid?:string|false; zero?:string; color?:string; label?:string; labels?:boolean; offset?:number; tickLength?:number; edge?:boolean; fontSize?:number };
interface PlotPanel {
  X(v:number):number; Y(v:number):number; R(v:number):number; grid:SceneItem[];
  curve(key:string,xs:ArrayLike<number>,ys:ArrayLike<number>,style?:Paint,right?:boolean): SceneItem;
  band(key:string,xs:ArrayLike<number>,low:ArrayLike<number>|number,high:ArrayLike<number>,fill:string,opacity?:number): SceneItem;
  stack(xs:ArrayLike<number>,layers:[string,ArrayLike<number>,string][]): SceneItem[];
  reference(key:string,axis:'x'|'y',at:number,style?:Paint): SceneItem;
  point(key:string,x:number,y:number,style?:Paint & Partial<Interactive> & {r?:number}):SceneItem;
}
type Revolution = { segments?: number; start?: number; sweep?: number };
type Sleeve = Revolution & { from: number; to: number; inner?: number; outer: number; steps?: number };
interface MeshGeometry { positions: ArrayLike<number>; indices: ArrayLike<number>; normals?: ArrayLike<number>; colors?: ArrayLike<number>; uvs?: ArrayLike<number> }
interface Paint { fill?: string; stroke?: string; strokeWidth?: number; strokeDasharray?: string; opacity?: number }  // a token '@series-1' (follows the theme) or any CSS colour; strokeDasharray "6 3"
interface Interactive {
  meta?: Record<string, unknown>;   // yours: read back via iron.query / humanDelta covers
  inert?: boolean;                  // the person can select any item and Delete it; true lets presses through a shape to what is under it.
                                    // A draggable item takes the press from fixed items drawn over it.
  drag?: { action: string }         // 2D stroke: the action gets key (original item key), start, current,
                                    // delta = current - start (all [x,y] in composition px), shift, alt, meta, phase and points.
                                    // 'move': new points only. 'end' and 'cancel': entire path.
                                    // Only 'end' writes set, as one undo step. Escape cancels; ui.state is not undone.
    | {                             // a native drag: live preview, snaps, one undo step on release
    axis?: 'x' | 'y' | 'xy';
    drives: DragTarget | { x: DragTarget; y: DragTarget };  // what the drag writes
    value?: number | { x: number; y: number };  // the driven field's current value (default: the item's px position)
    scale?: number;                 // field units per px (e.g. 1 / pxPerMm); default 1. A mesh3d follows the pointer along its scene's
                                    // x or y axis: field units per unit of the 3D scene there
    min?: number; max?: number;
    snap?: number[];                // field values it snaps to within 6 px (a detent)
  };
}
// Every item needs a key that never changes and is unique in the whole scene (groups included): it is the item's identity.
// The person can drag items with a drag; items without one stay where the model puts them.

declare const ui: {
  size(): { width: number; height: number };   // the box the layout gave this model (0: none set)
  derived<T>(f: () => T): () => T;
  state<T>(first: T | (() => T)): (() => T) & { set(v: T): void; update(f: (v: T) => T): void };
  buffer<T extends ArrayLike<unknown>>(first: T | (() => T)): (() => T) & { edit(f: (v: T) => void): void };
  tick(f: (dt: number) => void, o?: { while?: () => boolean }): void;
  each<T>(list: () => T[], key: (x: T, i: number) => string, make: (x: () => T, key: string, i: () => number) => SceneItem | SceneItem[]): SceneItem;
  when(on: () => boolean, then: () => SceneItem | SceneItem[], otherwise?: () => SceneItem | SceneItem[]): SceneItem;
  items(make: () => SceneItem[]): SceneItem;
  untrack<T>(f: () => T): T;
  points(p: Omit<Extract<SceneItem, { kind: 'points' }>, 'kind'>): SceneItem;
  // The layers of std:plot_panel for annotated scenes. Include p.grid before p.curve(), p.band(), p.point() etc.
  plot(o:{key:string;box:[number,number,number,number];x:PlotAxis;y:PlotAxis;right?:PlotAxis;baseline?:boolean}): PlotPanel;
  niceStep(span:number,count?:number):number;
  // Local axis +X, angles from +Y toward +Z. Trace the outer wall toward +X. For sharp edges repeat points with explicit normals.
  lathe(o: Revolution & { profile: [x:number, radius:number, nx?:number, nr?:number][] }): MeshGeometry;
  tube(o: Sleeve): MeshGeometry;  // closed tube or sleeve, including cut walls for a partial sweep
  tubeColors(o: Sleeve, sample: (x:number) => [number,number,number,number]): Float32Array;  // linear RGBA in tube vertex order
  arrow(o: {length:number; shaftRadius:number; headRadius:number; headLength:number; segments?:number}): MeshGeometry;
  copies(geometry: MeshGeometry, items: Omit<Extract<SceneItem, {kind:'mesh3d'}>, 'kind'|'shape'|'geometry'>[]): SceneItem[];
  circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;   // and rect, ellipse, line, polyline, path, text, group, mesh3d
  override(input: string, key: string, field: string): DragTarget;  // field of entry key in the overrides input named input
  input(name: string): DragTarget;                                   // a number param input itself
  fmt(x: number, digits?: number): string;
  mix(from: string, to: string, t: number): string;  // the colour t of the way between two, tokens too, in the theme shown
  measure(content: string, o?: { fontSize?: number; fontWeight?: number }): { width: number; height: number; ascent: number; lines: number };  // as Iron will draw it
  /** Text items that overlap neither each other nor the avoid boxes: each sits right, left, above or below its
   *  anchor point. Use it for labels on a drawing (pins, vias, curve ends) instead of hand-picked offsets. */
  labels(items: { key: string; x: number; y: number; content: string; fontSize?: number; fontWeight?: number; fill?: string }[],
    o?: { avoid?: [number, number, number, number][]; gap?: number; within?: [number, number, number, number] }): SceneItem[];
  stack(o: { x?: number; y?: number; flexDirection?: 'row' | 'column'; gap?: number; sizes: number[] }): { x: number; y: number }[];  // where each item starts
  grid(o: { x?: number; y?: number; width: number; columns: number; n: number; gap?: number; height?: number }): { x: number; y: number; width: number; height: number }[];  // n cells
};
`;

export const IDIOMS = String.raw`// ---- IDIOM 1: a flex page: params, a slider, a model, a readout, all in theme tokens ----
const idx = await iron.index();
const page = idx.compositions.find(c => c.dims === '2d')!.id;
const tx = await iron.tx();
// Flex as in CSS: a column that stretches its children (the default) holding a row whose flexGrow: 1
// column takes what the fixed side column leaves. Only the root has an x, y; colours are tokens.
const root = tx.stack(page, { x: 40, y: 40, width: 880, padding: 24, gap: 20, name: 'root' });
tx.createNode(root, 'text', { name: 'title', content: 'Dot spacing', fontSize: 22, fontWeight: 600, fill: '@ink' });
const row = tx.stack(root, { flexDirection: 'row', gap: 24, alignItems: 'start', name: 'row' });
const controls = tx.stack(row, { flexGrow: 1, gap: 16, name: 'controls' });
const side = tx.stack(row, { width: 240, gap: 12, name: 'side' });
// Library parts (iron.library.list(); describe one for its inputs) fill their column unless given a width.
const gap = tx.place('std:slider', controls, { inputs: { label: 'Gap', level: 30, min: 10, max: 60, unit: 1, step: 1, readout: true, suffix: ' px', color: '@accent' } });
const n = tx.createParam(page, 'count', 6);
const ov = tx.createOverrides(page, 'dot overrides');
const model = tx.createCodeModel(controls, { name: 'dots', height: 120, inputs: { gap: gap.out('value'), n, ov }, source: ${'`'}
${LIVE_EXAMPLES[0].source}
${'`'} });
const buttons = tx.stack(controls, { flexDirection: 'row', gap: 8, name: 'buttons' });
tx.place('std:button', buttons, { inputs: { label: 'Reset drags', target: ov, to: '{}' } });   // set, toggle or step one value
// One headline number with its unit, read against a reference; one colour per meaning, in drawing and legend.
tx.place('std:readout', side, { inputs: { label: 'Spread (px)', value: model.out('spread'), fontSize: 28, color: '@series-1', reference: 20, reference_label: 'limit' } });
tx.place('std:legend', side, { inputs: { entries: [{ label: 'at rest', color: '@series-1', style: 'dot' }, { label: 'moved', color: '@series-2', style: 'dot' }] } });
console.log(await tx.commit('dots study'));        // check status / error / layout
console.log(await iron.verify(page));               // after the last edit: the page as the person sees it
console.log(await iron.capture(page, { theme: 'dark' }));   // and in the other theme

// ---- IDIOM 2: change a model: read its source, edit, set (one undo step) ------
const m = (await iron.index()).codeModels.find(c => c.name === 'dots')!;
console.log((await iron.get(m.id)).source);
const tx2 = await iron.tx();
tx2.editModel(m.id, "r: 8,", "r: 10,");
console.log(await tx2.commit('bigger dots'));

// ---- IDIOM 3: act on what the person did -------------------------------------
const d = await iron.humanDelta();
// d.overrideChanges: their drags; d.annotations[i].target: the scene item a shape they drew marks
const crossed = d.annotations.map(a => a.target).filter(Boolean);
const tx3 = await iron.tx();
// Always remove marks once acted on, in the same commit: a mark left behind reads as unfinished work.
for (const a of [...d.annotations, ...d.outstanding]) tx3.delete(a.id);
// …then setCodeModel with a source that leaves out the crossed keys (e.g. a 'removed' param or list in the source)
await tx3.commit('remove crossed dots');

// ---- IDIOM 4: programmable drag — two rotary handles, one stroke action ----
const rotary = await iron.tx();
const panel = rotary.createComposition('Angles', '2d');
rotary.createCodeModel(panel, { name: 'angles', inputs: {
  tilt: rotary.createParam(panel, 'tilt', 0.4), roll: rotary.createParam(panel, 'roll', 1.2)
}, source: ${'`'}
${LIVE_EXAMPLES[2].source}
${'`'} });
const proposed = await rotary.preview({ composition: panel });
if (proposed.ok) await rotary.commit('Add rotary handles', proposed.version);

// ---- IDIOM 5: source workspace — search every model, edit several and a param in one guarded commit ----
const { matches, truncated, version } = await iron.source.search(/const scale = \d+/, { context: 1 });   // compact: id, rev, line, numbered context
if (!matches.length || truncated) return 'Narrow the search by ids or check the pattern';
console.log(matches.map(m => m.text).join('\n'));
const lines = await iron.source.read(matches[0].id, { around: matches[0].line });     // ≤ 200 numbered lines when you need more
const batch = await iron.tx();
for (const m of matches) batch.editModel(m.id, m.match, m.match.replace(/\d+$/, n => String(+n * 2)), { rev: m.rev });
batch.setParam((await iron.index()).params[0].id, 7);   // ordinary property changes join the same transaction
const look = await batch.preview({ composition: (await iron.index()).compositions[0].id });   // look.sources: each diff
if (!look.ok) return look.errors;   // a missing, ambiguous or stale match names its line; nothing changed
const done = await batch.commit('Double every scale', version);   // all or nothing, one undo step; refused if a source changed since read
return { ok: done.ok, errors: done.errors, sources: done.sources, models: done.codeModels };

// ---- IDIOM 6: a simulation: state, a buffer changed in place, a clock, a button and a plot ----
const sim = await iron.tx();
const stage = sim.createComposition('Gas', '2d');
const running = sim.createParam(stage, 'running', true);
const gas = sim.createCodeModel(stage, { name: 'gas', x: 40, y: 80, inputs: { count: sim.createParam(stage, 'count', 40), speed: sim.createParam(stage, 'speed', 60), running, seed: sim.createParam(stage, 'seed', 1) }, source: ${'`'}
${LIVE_EXAMPLES[1].source}
${'`'} });
sim.place('std:button', stage, { x: 40, y: 32, width: 90, inputs: { label: gas.out('label'), model: gas, action: 'toggle' } });
console.log(await sim.commit('Add a gas'));

// ---- IDIOM 7: a narrative: a text whose words move the page (NARRATIVES) ------
const why = await iron.tx();
const oven = why.createComposition('Oven', '2d');
const heat = why.createParam(oven, 'heat', 300, { names: { melting: 1687 } });   // °C: the crystal and the heater both follow it, so it is the page's
// Each thing that the text speaks of is a part (PARTS). The clamp has a setting of its own, how far it is open.
const Clamp = why.defineComponent('clamp', { width: 60, height: 180, inputs: { open: 0 }, kernel: ${'`'}defineModel(({ open }, ui) => ({ scene: [0, 1].map((i) => ui.rect({ key: 'jaw' + i, x: 0, y: () => i ? 110 + 40 * open() : 30 - 40 * open(), width: 60, height: 40, fill: '#6b7280' })) }));${'`'} });
const Crystal = why.defineComponent('crystal', { width: 300, height: 40, inputs: { heat: 300 }, kernel: ${'`'}defineModel(({ heat }, ui) => ({ scene: [ui.rect({ key: 'bar', x: 0, y: 0, width: () => 200 + 0.05 * heat(), height: 40, fill: '#4e79a7' })] }));${'`'} });
why.place(Crystal, oven, { name: 'crystal', x: 220, y: 230, inputs: { heat } });
why.place(Clamp, oven, { name: 'clamp', x: 180, y: 160 });
const heater = why.createNode(oven, 'group', { name: 'heater', x: 220, y: 360, width: 300, height: 40 });   // no settings: a group and its drawing
why.createCodeModel(heater, { name: 'heater drawing', inputs: { heat }, source: ${'`'}defineModel(({ heat }, ui) => ({ scene: [0, 1, 2, 3, 4].map((i) => ui.circle({ key: 'coil' + i, cx: 30 + 60 * i, cy: 20, r: 12, fill: 'none', strokeWidth: 4, stroke: () => ui.mix('#9ca3af', '#ea580c', Math.min(1, heat() / 1687)) })) }));${'`'} });
const text = why.createNarrative('Why it lets go', ${'`'}# Why it lets go

::view[A crystal in an oven.]{show=Oven heat=300}

The crystal is clamped at one end. :go[Turn the oven up,]{heat=900} and it grows.

:go[At its melting point]{heat=melting focus=crystal} the :go[clamp opens]{clamp.open=1} and it :go[falls.]{crystal.y=300 heater.opacity=0.3}
${'`'});
const seen = await why.preview({ shots: [1, 3].map(step => ({ source: oven, narrative: text, step })) });   // look before you commit
if (!seen.ok) return seen;
return await why.commit('Tell why it lets go');   // a name that finds nothing, or a value that can't be set, is an error here

`;

/** How a narrative is written (narrative-panel.md §10). */
const NARRATIVES = `// ---- NARRATIVES ------------------------------------------------------------
// A narrative is markdown (headings, paragraphs, lists, quotes, code) in a panel beside the pages. It is told in steps: the person goes on with an
// arrow key, reads or scrolls, or drags along the words, and the page follows. A new step has the place its words have. It says nothing of seconds: there are none in it.
//   ::view[Caption.]{show=springs pitch=2}      a line of its own: from here on, page 'springs' is meant, with pitch at 2
//   :go[The gap closes]{gap=1 bar.fill=#dd3333}  a step: with these words gap goes to 1 and the bar turns red, together
//   :go[The ball rolls,]{ball.x=400 over=stops} … :go[turns red,]{ball.fill=#dd3333} … :go[and stops.]{as=stops}
//                                               a change that takes until a later step is done, which has a name (as) for it; others happen meanwhile
//   :go[The wheel turns.]{wheel.running=true until=off} … :go[It is switched off.]{as=off}   goes back in that step to what the page and the steps up to there make of it
//   {x=3; running=true until=off}               changes with other ends are set apart by ;
//   :go[First :go[one]{a=1}, then :go[two]{b=1}.]{c=5}   steps in a step: c changes across both
//   ::step{gap=2}                               a line of its own: a step without words
// A step is a thing of its own in the document, and words only link to it. iron.narrative(name).markdown has the ids of its steps; pass it back with them:
//   :go[The gap closes]{#4F gap=1}   read             :go[It shuts]{#4F gap=2 as=shut}   written: the same step, in other words, which now does this and has a name
//   :go[It shuts]{#4F}               a link: the step stays as it is        :go[It shuts]{gap=2}   WRONG for a change: a new step, after the old one, which still happens
// Beside an id stands all that the step is: leave out gap=, over=, until=, as= or focus= and it has none any more (a page stays: ::view{#4A heat=300} still shows its page).
// A step without an id is a new one, after the last one read by then. To leave words out takes no step away: it still happens (commit names them:
// stepsWithoutWords); tx.delete('#4F') does. A second text on the same steps, for other readers: createNarrative(name, ':go[Shut.]{#4F} …') with ids of the first;
// what it writes without an id is a new step for both, and a new ::view turns the page for both: it needs none, or a link to the one there is, ::view{#4A}.
// Moved words move no step. To move one: in one transaction tx.delete('#4F') and write it without its id where it belongs, and anew each until= or over= that named it. The steps are the line of the text, which stays when the text is deleted: if no other text
// is about it, delete iron.narrative(name).line too.
//   :e[the bar]{bar}                            names a thing: pointing at the words lights it up
//   :val{gap digits=1}                          the value as it is now
// Names are those of the page: a param by its name, a placed part's input as part.input (laser.power=40), a shape's property as shape.property (bar.x, bar.fill, bar.opacity).
// focus="bar ruler" on a step brings things into sight. time="name of a clip" (or a number) plays the page's own timeline up to its end.
// What stands at a step is the document and all that was changed up to there, so say only what changes. Reading writes nothing, and what a formula works out can't be set: set what it reads.
// A colour of the theme (@accent) is such a formula: a step writes #rrggbb, on a shape whose own colour is #rrggbb. To change between theme colours, set a param they are chosen by.
// A step says what happens to a thing, by its name: heater.opacity=1, spring.stretch=40, crystal.y=220 (see PARTS). Change what means something: one knob of a part (laser.power) rather than ten colours.
// What goes on by itself while the person thinks (a wheel that keeps turning) is no change with an end: let the step switch it on, and say until when. The wheel turns by a clock of its own (ui.tick, std:clock) whatever step is read.
// A number that means nothing to a reader should have a name: createParam(page, 'heat', 300, { names: { melting: 1687 } }), then heat=melting.
// Write words a person wants to read. A step lies on the words that say the same; most sentences have none.
`;

export const CODE_RULE = `FORMULA OR CODE: a formula ({ bind }) only wires values, or follows a drag or the cursor in the same frame (a part's x bound to a param, a colour to a token). Anything that is an algorithm (loops, searches, fits, layout, scales, ticks, path generation, statistics, colour maps, solvers) goes in a code model's source.
Never invent XML tags or formula syntax. Write TypeScript scripts with the iron_run tool and plain JavaScript in code model sources. Keep separate concerns in separate small code models wired through params.
FINAL CHECK: after editing 2D content, finish with return await iron.verify() and inspect each returned image and layout report at the standard page size (the ${FRAME_W} × ${FRAME_H} presentation frame), with what runs past its edges and which code model draws it. Use iron.capture for 3D. A crop may hide overflow. If it reports problems, fix them, commit, and verify again. A run that edits says presentation.verified: false until you do.`;

/** The system prompt for an agent driving Iron in code mode. */
export function codePrompt(): string {
  return `You build and edit interactive engineering and science documents in Iron, a native 2D/3D canvas app, for a person who works in it with you: they drag things, move sliders, press Cmd+Z and draw marks between your turns.

TOOLS
- iron_run: run a TypeScript script against the \`iron\` SDK below. Top-level await; console.log and the returned value come back.
- iron_capture: a PNG of a composition as rendered, after its frame (how its pixels map to the composition: iron.fromPixel(frame, pixel); frame.presentation: how it relates to what the person sees). iron.capture does the same inside a script; iron.verify() is the final full-frame check.
- iron_index / iron_library / iron_human_delta: shortcuts for iron.index() / iron.library.list() and describe(name) / iron.humanDelta().

${IRON_D_TS}
${NARRATIVES}
${IDIOMS}
RULE
${CODE_RULE}`;
}
