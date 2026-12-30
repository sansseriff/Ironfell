/**
 * The shell's handle on the authored document: save, load, and views.
 *
 * Everything crosses as messages keyed by `requestId`, so this works the same
 * over the worker's postMessage and the main-thread adapter. The store pushes
 * `documentChanged` whenever its version advances, and the client re-reads
 * the view it is showing. Reactive fields are Svelte 5 runes, so components
 * bind to them directly.
 *
 * Also exposed as `window.__iron` for driving and debugging:
 *   await __iron.save()            -> canonical JSON string
 *   await __iron.load(text)        -> replaces the document
 *   await __iron.view({fidelity:'summary', depth: 2})
 *   await __iron.edit('<edit>…</edit>')   -> apply markup as a transaction
 *   await __iron.bench(20, 200)    -> the solver benchmark in this build (JSON)
 *   __iron.selection()             -> picked node ids, in pick order
 *   await __iron.link('#a', '#b', keep?) -> link two pictures (ECM §7.2)
 *   await __iron.counterparts('#a')     -> every picture of #a's entity
 *   await __iron.focus('#a')       -> "Show in": frame #a in its panels
 *   await __iron.session()         -> the session's selection [{node, panel, chain, …}]
 *   await __iron.stress(5000)      -> add the render benchmark's `stress` composition
 *   await __iron.meters(100)       -> add the instance-cache benchmark's `meters` composition
 *   await __iron.timings(reset?)   -> per-phase CPU render timings since the last reset, raster tiles under `raster`
 *   await __iron.raster(enabled?, budgetMb?) -> raster tiles on (default) or off, every view live, and the atlas budget (0: 256 MB); returns the raster report
 *   await __iron.signals()         -> runtime signals: producers, published leaves, conflicts
 *   await __iron.producer('gas', 'freeze' | 'stop' | 'run') -> commit a producer's values as one transaction and stop it, stop, or run
 *   __iron.copied()                -> the last fragment Cmd+C or Cmd+X copied in this tab
 *   __iron.paste(text?)            -> paste a fragment (default: the last copied), as a paste event does
 *   await __iron.exportSvg(scope?) -> SVG text of a composition (id or name), a node, or 'selection' (default)
 *   await __iron.importSvg(text)   -> import SVG as a paste: {ok, cuts, nodes, anchors, definitions, references}; placed next frame
 *   await __iron.importSvg(text, {share: false}) -> the same with repeated pieces drawn out, no references
 *   await __iron.computed('#a')    -> #a's resolved behaviour, each value with its rule (contexts.md §2.6): {values, text}
 *   await __iron.contexts()        -> the built-in contexts (`std:*`) in their markup
 *   await __iron.viewContext('viewer') -> a view's focus (world, scope, states), palette and keys, each with its rule
 *   await __iron.netlist('circuit') -> a schematic sheet's netlist, SPICE-like, with each net's voltage
 *   __iron.scope()                 -> the open scope (plans/specs/scopes.md): {current, readOnly, notice, storage}
 *   await __iron.flush()           -> write the open scope's pending transactions now
 *   await __iron.scopes.list()     -> stored scopes with sizes; also create(kind?, name?), open(id), rename(name),
 *                                     duplicate(), remove(id), exportText(), importText(text, name), takeOver()
 *   __iron.undo()                  -> undo, as Cmd+Z does
 *
 * Scopes persist to OPFS unless the page is ephemeral: `?demo` (the driver
 * adds it), `?stress=` or `?meters=`, the native build, or no OPFS. Then the
 * demo opens unsaved, as before scopes.
 */
import { demoDocument } from '../demo';
import { QuerySubscriptions } from './query_subscriptions';
import { CaptureFonts } from './capture_fonts';
import { PendingRequests } from './pending_requests';
import type { ClientRequest, RequestPayload, UiRequest, UiEvent } from './protocol';
import { lastCopied } from './clipboard';
import { controlState, runCommand, type MenuItem } from './commands.svelte';
import { documentArguments, type DocumentCommand, type ReplyOf } from './protocol.generated';
import { account, sharedSchema, signInUrl } from './remote_scopes';
import { Scopes, webLocks, type ScopeState } from './scopes';
import { OpfsScopeStorage } from './scope_storage';
import { checkImages, packScopeFile, unpackScopeFile } from './scope_archive';
import { persistent, scopesUrl, showScope, takeOpeningFile, target } from '../route';
import { isNativeHost } from './native_host';
import { makeCodeTools, waitForModels } from '../model/code-tools';
import { ImageAssetLoader } from './image_plane';
import { theme as appTheme } from './theme.svelte';

/** Whether this page keeps its document (scopes.md D11). */
export type Fidelity = 'skeleton' | 'summary' | 'full';

export interface ViewQuery {
  scope?: string | null;
  fidelity: Fidelity;
  depth?: number | null;
  /** Instances whose derived insides to show (component-model.md §9). */
  expand?: string[];
}

/** The pointer's tools and their keys (Figma's). */
export type Tool = 'select' | 'pen' | 'rect' | 'ellipse' | 'text' | 'port' | 'empty' | 'table' | 'wire' | `place:${string}`;

/** A composition root of the document, or of the session (the timeline,
 *  Stats, the library's), as `compositions` lists them. */
/** `embedded`: another of the document's compositions shows it in a frame. */
export interface CompositionEntry { id: string; name: string | null; dims: string; session: boolean; embedded: boolean }

/** What the dock shows views of: a stored scope (its id and saved layout),
 *  or an unsaved page (`page`, its layout in browser storage). */
export interface OpenedDocument { key: string; saved: string | null }

const PAGE_LAYOUT_KEY = 'iron.workspace.v9';

const OTHER_VERSION = 'It was saved by a different version of Iron, and this version cannot read it. The saved copy has not been changed.';

/** Why a document did not open, for a person: another version's format is
 *  the one reason that needs more than the error's own words. */
function openProblem(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  return /schema \d+ is not supported/.test(text) ? OTHER_VERSION : text;
}

export class DocumentClient {
  view = $state('');
  private documentLife = new AbortController();
  private captureFonts = new CaptureFonts();
  private replaceDocument() {
    this.documentLife.abort(new Error('Document replaced'));
    this.documentLife = new AbortController();
  }
  version = $state(0);
  fidelity: Fidelity = $state('full');
  depth: number | null = $state(null);
  error = $state('');
  /** Why the document the page asked for did not open, for App's dialog. */
  openProblem = $state('');

  // What the pointer picked and hovers, as node ids (pushed by the engine).
  selection: string[] = $state([]);
  hovered: string[] = $state([]);
  /** Every picture of the first selected node's entity, for "Show in". */
  counterparts: { entity: string | null; figures: { node: string; composition: string | null; name: string | null }[] } =
    $state({ entity: null, figures: [] });
  /** The tool the pointer drives (`select`, `pen`, `rect`, `ellipse`), as
   *  the engine reports it. */
  tool: Tool = $state('select');
  /** What each view offers, by panel, resolved from its focus context
   *  (plans/specs/contexts.md §2.7): its palette (`select rect|ellipse pen`,
   *  `|` sharing a slot) and keymap (`v:select r:rect`). */
  focus: Record<string, { palette: string; keys: string; commands: string }> = $state({});
  /** The open right-click menu (EngineEvent `menu`): the view it is for, its
   *  items (`null` a divider), and where the click was, in window and canvas
   *  CSS px. */
  menu: { panel: string; items: (MenuItem | null)[]; client: { x: number; y: number }; canvas: { x: number; y: number }; at: number } | null = $state(null);
  private menuAnchor: { client: { x: number; y: number }; canvas: { x: number; y: number } } | null = null;
  /** Font families whose files have arrived (plans/specs/text.md §4), so
   *  the picker can mark what will draw at once. */
  loadedFonts: string[] = $state([]);
  /** The canvas text edit, as the engine last reported it: which node, and
   *  the selection (UTF-16 offsets). Styling goes to a selected range. */
  textEdit: { active: boolean; node: string; anchor: number; focus: number } = $state({ active: false, node: '', anchor: 0, focus: 0 });
  /** Editing a shape's points would cut bindings or clips: what they are,
   *  for the dialog. Answered with `toPath(node, true)` or dismissed. */
  convertQuestion: { node: string; type: string; cuts: string[] } | null = $state(null);
  /** A link dropped on a main's part, waiting for its mapping
   *  (component-authoring.md §3; `lib/LinkPopover.svelte`). */
  linkDrop: { spec: string; node: string; x: number; y: number } | null = $state(null);
  /** The last double-click that asked to open something (EngineEvent `open`). */
  opened: { panel: string; node: string; name: string; standsFor: string | null; at: number } | null = $state(null);
  /** A pending merge question from Link (ECM I5): the person picks the survivor. */
  question: any = $state(null);

  private post: ((data: UiRequest) => void) | null = null;
  private pending = new PendingRequests();
  private subscriptions = new QuerySubscriptions(command => this.request('documentCall', documentArguments(command)), interest => this.post?.({ty:'setUiInterest', ...interest}));
  sessionVersion = $state(0);
  resolvedVersion = $state(0);
  canUndo = $state(false);
  canRedo = $state(false);
  generation = $state(0);
  documentEpoch = $state(0);
  private sessionId = 0;
  private viewGeneration = 0;
  private counterpartGeneration = 0;
  private stopCounterparts: (() => void) | null = null;
  /** A document to load into the next engine: what a restart (the
   *  Settings dialog) carries over on an unsaved page. */
  private carried: string | null = null;
  /** Whether the page has made its first document (the boot: a scope, or
   *  the demo with `?stress=` and `?meters=`). */
  private booted = false;
  /** Whether this session's engine has been given its document. */
  private sessionStarted = false;
  /** Every composition root, kept current while the engine runs (the
   *  dock's tab titles and its missing-composition views read it).
   *  `compositionsKnown` turns true at the first answer for this document. */
  compositions: CompositionEntry[] = $state([]);
  compositionsKnown = $state(false);
  private bySource = $derived.by(() => {
    const all = new Map<string, CompositionEntry>(), document = new Map<string, CompositionEntry>();
    for (const c of this.compositions) {
      for (const entries of c.session ? [all] : [all, document]) {
        entries.set(c.id, c);
        if (c.name && !entries.has(c.name)) entries.set(c.name, c);
      }
    }
    return { all, document };
  });
  composition(source: string, includeSession = true) {
    return (includeSession ? this.bySource.all : this.bySource.document).get(source);
  }
  private compositionWatchers = new Set<(list: CompositionEntry[]) => void>();
  private stopCompositions: (() => void) | null = null;
  /** The document the dock last laid out, and who wants to know. */
  private openedDocument: OpenedDocument | null = null;
  private openedWatchers = new Set<(opened: OpenedDocument) => void>();
  /** The open scope, kept durable; null on an ephemeral page. One per page,
   *  across engine restarts. */
  readonly scopes: Scopes | null = persistent()
    ? new Scopes({ command: command => this.command(command), save: () => this.save(), demo: demoDocument, installed: () => this.settled() }, new OpfsScopeStorage(), webLocks())
    : null;
  /** Content-addressed image asset storage, remote sync, and engine hydration. */
  readonly imageAssets = new ImageAssetLoader({
    command: command => this.command(command),
    scopes: () => this.scopes,
    generation: () => this.generation,
    documentEpoch: () => this.documentEpoch,
  });
  peers = $state<{clients: number[]; following: number | null}>({clients: [], following: null});
  scope: ScopeState = $state({ current: null, readOnly: false, notice: '', storage: 'off' });
  private pageHooks = false;

  init(post: (data: UiRequest) => void, sessionId: number) {
    this.dispose();
    this.sessionId = sessionId;
    this.generation++;
    controlState.placing = '';
    controlState.visible = true;
    this.pending.attach(sessionId);
    this.post = post;
    this.sessionStarted = false;
    this.scopes?.pause();
    if (this.scopes && !this.pageHooks) {
      this.pageHooks = true;
      // The address names the open scope, so a reload reopens it.
      this.scopes.onChange = state => {
        const connected = state.room === 'live' || state.room === 'sending';
        const reconnected = connected && (this.scope.room === 'offline' || this.scope.room === 'recovering');
        this.scope = state;
        if (state.current) showScope(state.current.id);
        if (!connected) this.peers = { clients: [], following: null };
        if (reconnected) void this.imageAssets.sync();
      };
      window.addEventListener('beforeunload', event => {
        if (this.scope.room && this.scope.room !== 'live' && this.scope.room !== 'cached') {
          event.preventDefault();
          event.returnValue = true;
        }
      });
      this.scopes.onOpened = (meta, workspace) => void this.documentOpened({ key: meta.id, saved: workspace });
      // Write the last batch when the tab is hidden or closed (§4.2).
      document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') void this.scopes!.flush(); });
      window.addEventListener('pagehide', () => void this.scopes!.flush());
    }
    this.error = '';
    const view = (q: ViewQuery) => this.request('documentView', { query: { scope: null, depth: null, ...q } });
    (window as any).__iron = {
      engine: __IRON_ENGINE__,
      // Diagnostic access to JSON-returning operations, including contract errors.
      command: (command: DocumentCommand) => this.command(command),
      rawDocumentCall: async (fn: string, args: unknown[]) => JSON.parse(await this.request('documentCall', { fn, args })),
      subscriptions: () => this.subscriptions.stats(),
      protocolState: () => ({ engine: __IRON_ENGINE__, generation: this.generation, pending: this.pending.size, session: this.sessionId, version: this.version, sessionVersion: this.sessionVersion, resolvedVersion: this.resolvedVersion, canUndo: this.canUndo, canRedo: this.canRedo }),
      save: () => this.save(),
      load: (text: string) => this.load(text),
      scope: () => this.scopes?.state() ?? this.scope,
      flush: () => this.scopes?.flush(),
      // The scope menu's actions (scopes.md §6), for the driver.
      scopes: {
        remote: (token?: string) => this.scopes?.remote(token),
        list: () => this.scopes?.list() ?? Promise.resolve([]),
        create: (kind: 'empty' | 'demo' = 'empty', name?: string) => this.scopes?.create(kind, name),
        open: (id: string) => this.scopes?.open(id),
        rename: (name: string) => this.scopes?.rename(name),
        duplicate: () => this.scopes?.duplicate(),
        remove: (id: string) => this.scopes?.remove(id),
        exportText: () => this.scopes?.exportText(),
        importText: (text: string, name: string) => this.scopes?.importText(text, name),
        takeOver: () => this.scopes?.takeOver(),
      },
      undo: () => this.undo(),
      view,
      edit: (xml: string, label?: string) => this.edit(xml, label),
      // The agent's code mode (plans/specs/code-model-experiment.md §2.5):
      // index, run, capture, humanDelta, mark.
      runInDocument: async (id: string, script: string, token?: string) => (await import('./document_agent')).runInDocument(id, script, token),
      code: makeCodeTools({
        documentSignal: () => this.documentLife.signal,
        view,
        command: command => this.command(command),
        subscribe: (command, value) => this.subscribe(command, value),
        picture: (source, options) => this.capturePicture(source, undefined, options),
        preview: request => this.preview(request),
        selection: () => [...this.selection],
      }),
      bench: async (iterations = 20, repeats = 200) =>
        JSON.parse(await this.request('solveBench', { iterations, repeats })),
      selection: () => [...this.selection],
      hovered: () => [...this.hovered],
      link: (a: string, b: string, keep = '') => this.link(a, b, keep),
      counterparts: (node: string) => this.command({ op: 'counterparts', node: node }),
      focus: (node: string) => this.command({ op: 'focus', node: node }),
      toPath: (node: string, force = false) => this.toPath(node, force),
      convertQuestion: () => this.convertQuestion,
      // The selection as the store's session records it, with how each
      // node was reached (panel, chain).
      session: () => this.command({ op: 'selection' }),
      // The render benchmark (roadmap stage H): a composition of `shapes`
      // shapes, and per-phase CPU timings (`src/perf.rs`).
      stress: (shapes = 5000) => this.command({ op: 'stress', shapes: shapes }),
      // The instance-cache benchmark: `n` dial meters, the first driven by
      // a slider (plans/specs/instance-cache.md phase 0).
      meters: (n = 100) => this.command({ op: 'meters', n: n }),
      spatial: (enabled = true) => this.command({ op: 'spatial', enabled: enabled }),
      // Object snapping for the select tool (plans/specs/snapping.md).
      snapping: (enabled = true) => this.command({ op: 'snapping', enabled: enabled }),
      // Tables (plans/specs/layout-and-tables.md): make one from a spec
      // ({parent, x, y, rows, preset, header, label_col, emphasis, align}),
      // and edit one's structure ('add_row', 'merge', 'preset:boxed', …).
      table: (spec: object) => this.command({ op: 'table', spec: JSON.stringify(spec) }),
      tableEdit: (table: string, verb: string, cells: string[] = []) => this.command({ op: 'table_edit', table: table, verb: verb, cells: JSON.stringify(cells) }),
      // Contexts (plans/specs/contexts.md): a node's resolved behaviour with
      // the rule behind each value, and the built-in library's markup.
      computed: (node: string) => this.command({ op: 'computed', node: node }),
      contexts: () => this.command({ op: 'contexts' }),
      viewContext: (panel: string) => this.command({ op: 'view_context', panel: panel }),
      // Schematics (plans/specs/schematic.md): a sheet's netlist.
      netlist: (sheet: string) => this.command({ op: 'netlist', sheet: sheet }),
      timings: (reset = false) => this.command({ op: 'timings', reset: reset }),
      // Raster tiles for cold chunks (render-cache.md §5); off draws live.
      raster: (enabled = true, budgetMb = 0) => this.command({ op: 'raster', enabled: enabled, budget_mb: budgetMb }),
      // The runtime signal layer (vision 10 §4) and its host producers.
      signals: () => this.command({ op: 'signals' }),
      producer: (name = 'gas', action = 'freeze') => this.command({ op: 'producer', name: name, action: action }),
      // Free running (free-running.md): a composition's run mode, by id or
      // name ('auto' | 'always' | 'on_demand'), and whether it is live.
      runMode: (source: string, mode: string) => this.command({ op: 'set_run_mode', source: source, mode: mode }),
      compositionInfo: (source: string) => this.command({ op: 'composition_info', source: source }),
      exportSvg: async (scope = 'selection') => {
        const r = await this.exportSvg(scope);
        if (!r.ok) throw new Error(r.error);
        return r.svg;
      },
      exportSvgCuts: async (scope = 'selection') => (await this.exportSvg(scope)).cuts,
      importSvg: (text: string, opts?: { share?: boolean }) => this.importSvg(text, opts),
      copied: () => lastCopied(),
      paste: (text?: string) => {
        const dt = new DataTransfer();
        dt.setData('text/plain', text ?? lastCopied());
        window.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt }));
      },
    };
  }

  subscribe<T>(command: DocumentCommand, value: (result: T) => void, error?: (error: unknown) => void, panel?: string) {
    return this.subscriptions.subscribe(command, value, error, panel);
  }
  /** What moves values that no commit has kept (EngineEvent `motion`). */
  motion: 'drag' | 'play' | null = null;
  private panelInUse: string | undefined;
  /** The panel last pressed or focused. Every other holds still while something
   *  moves (plans/specs/one-graph.md §2.8). */
  usePanel(panel: string | undefined) {
    this.panelInUse = panel;
    this.subscriptions.use(panel);
  }
  /** Whether a panel that polls should leave the engine alone for now. */
  holdsStill(panel: string | undefined) {
    return this.motion !== null && (panel === undefined || panel !== this.panelInUse);
  }
  undo() { void this.runCommand('undo'); }
  redo() { void this.runCommand('redo'); }

  /** Run a command by id (commands.rs): a menu item, a button. `at` is the
   *  canvas point a right-click was at, for Paste here. */
  runCommand(id: string, at: { x: number; y: number } | null = null) {
    const post = this.post;
    return post ? runCommand(post, id, at) : Promise.resolve();
  }

  /** A right-click on the canvas at these points: the engine selects what
   *  it is on and answers with the view's menu (`menuArrived`). */
  openMenu(client: { x: number; y: number }, canvas: { x: number; y: number }) {
    this.menuAnchor = { client, canvas };
    this.post?.({ ty: 'mousemove', x: canvas.x, y: canvas.y });
    this.post?.({ ty: 'menu' });
  }

  menuArrived(panel: string, items: (MenuItem | null)[]) {
    const anchor = this.menuAnchor;
    this.menuAnchor = null;
    this.menu = anchor && items.length ? { panel, items, ...anchor, at: performance.now() } : null;
  }

  /** Pick a tool, as its key would (V select, P pen, R rectangle, O ellipse). */
  setTool(tool: Tool) {
    this.post?.({ ty: 'toolKey', key: `tool:${tool}`, m: 0 });
  }

  /** Turn a rect or an ellipse into a path, as editing its points does.
   *  Without `force` it refuses when that would cut a binding or a clip,
   *  and lists them in `cuts`. */
  async toPath(node: string, force = false): Promise<{ ok: boolean; cuts?: string[]; error?: string }> {
    return this.command({ op: 'to_path', node: node, force: force });
  }

  /** SVG of a composition (id or name), a node, or `selection`, and what
   *  it could not carry (plans/specs/svg-import-export.md). */
  async exportSvg(scope: string): Promise<{ ok: boolean; svg?: string; cuts?: string[]; error?: string }> {
    const ready = await waitForModels(this, scope, 10000, this.documentLife.signal);
    if (ready.timedOut) return { ok: false, error: 'Models did not settle before SVG export' };
    const r = await this.command({ op: 'export_svg', scope });
    for (const cut of r.cuts ?? []) console.info(`export SVG: ${cut}`);
    return r;
  }

  async capturePicture(source: string, signal?: AbortSignal, options?: import('../model/capture-frame').CaptureOptions) {
    // Another theme than the app shows: a throwaway copy draws it, so the app never switches.
    if (options?.theme && (options.theme === 'dark') !== appTheme.dark) return this.themedPicture(source, options);
    const life = this.documentLife.signal;
    const deadline = AbortSignal.any([this.documentLife.signal, AbortSignal.timeout(15000), ...(signal ? [signal] : [])]);
    const { readyPicture } = await import('./ready_picture');
    return readyPicture({
      call: command => {
        life.throwIfAborted();
        return this.request('documentCall', documentArguments(command));
      },
      fonts: this.captureFonts,
      models: async () => {
        const ready = await waitForModels(this, source, 10000, deadline);
        if (ready.timedOut) throw new Error('Models did not settle before capture');
      },
      textures: async source => {
        const hashes = await this.command({ op: 'image_demand', source });
        deadline.throwIfAborted();
        await Promise.all(hashes.map(async hash => {
          if (!await this.imageAssets.hydrateHash(hash)) throw new Error(`Missing image asset ${hash}`);
        }));
      },
    }, source, options ?? {}, deadline);
  }

  /** A picture of `source` in `options.theme`, from a preview with no intents. */
  private async themedPicture(source: string, options: import('../model/capture-frame').CaptureOptions) {
    if (options.panel) throw new Error('capture: a panel shows the app\'s theme; pass region instead of panel to picture another theme');
    const r = await this.preview({ intents: '[]', shots: [{ source, theme: options.theme, ...(options.region ? { region: options.region } : {}), ...(options.density !== undefined ? { density: options.density } : {}) }] });
    const shot = r.shots[0];
    if (!r.ok || !shot?.ok || !shot.image) throw new Error((shot?.errors ?? r.errors ?? []).map((e) => e.message).join('; ') || 'Could not capture composition');
    const node = shot.frame?.composition;
    return { ...shot.image, ...(node ? { node } : {}), ...(shot.frame ? { frame: shot.frame } : {}), ...(shot.pixels ? { pixels: shot.pixels } : {}), version: r.version ?? this.version };
  }

  /** `tx.preview`: the intents applied to a read-only copy of this document in a
   *  throwaway engine, and pictures of one or more compositions (runtime/preview.ts). */
  async preview(request: import('./preview').PreviewRequest): Promise<import('./preview').PreviewAnswer>;
  async preview(request: import('./preview').PreviewBatchRequest): Promise<import('./preview').PreviewBatchAnswer>;
  async preview(request: import('./preview').PreviewRequest | import('./preview').PreviewBatchRequest): Promise<import('./preview').PreviewAnswer | import('./preview').PreviewBatchAnswer>;
  async preview(request: import('./preview').PreviewRequest | import('./preview').PreviewBatchRequest): Promise<import('./preview').PreviewAnswer | import('./preview').PreviewBatchAnswer> {
    if (import.meta.env.MODE !== 'native' && !isNativeHost()) {
      const revision = this.documentLife.signal;
      const { runPreview } = await import('./preview');
      // Unless told otherwise, a preview shows the theme the app shows.
      const shown = appTheme.dark ? 'dark' as const : 'light' as const;
      const themed = 'shots' in request && Array.isArray(request.shots)
        ? { ...request, shots: request.shots.map((s) => (s && typeof s === 'object' ? { ...s, theme: s.theme ?? shown } : s)) }
        : { ...request, theme: (request as import('./preview').PreviewRequest).theme ?? shown };
      return runPreview(() => this.save(), themed, undefined, hash => this.imageAssets.read(hash), revision);
    }
    const errors = [{ message: 'preview needs the browser engine' }];
    return 'shots' in request && request.shots !== undefined
      ? { ok: false, version: this.version, shots: [], errors }
      : { ok: false, version: this.version, errors };
  }

  /** Import SVG text as a paste: under the pointer or at the view's centre,
   *  one "import SVG" transaction. `cuts` lists what it could not carry. */
  async importSvg(text: string, opts: { share?: boolean } = {}): Promise<{ ok: boolean; cuts?: string[]; nodes?: number; anchors?: number; definitions?: number; references?: number; error?: string }> {
    // Repeated pieces come in as references to definitions; `share: false`
    // draws every one out in full, the reference the sharing is checked
    // against (plans/specs/instance-cache.md phase D).
    const r = await this.command({ op: opts.share === false ? 'import_svg_flat' : 'import_svg', text });
    if (!r.ok) this.error = `import SVG: ${r.error}`;
    return r;
  }

  /** Export `scope` as an .svg download named after it. */
  async downloadSvg(scope: string, name = 'iron'): Promise<void> {
    const r = await this.exportSvg(scope);
    if (!r.ok || !r.svg) {
      this.error = `export SVG: ${r.error ?? 'nothing to export'}`;
      return;
    }
    this.error = '';
    const url = URL.createObjectURL(new Blob([r.svg], { type: 'image/svg+xml' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `${name.replace(/[^\w.-]+/g, '-')}.svg`;
    a.click();
    URL.revokeObjectURL(url);
  }

  /** Apply `<edit>` markup as one transaction. Resolves with the outcome. */
  async edit(xml: string, label?: string): Promise<any> {
    const life = this.documentLife.signal;
    const { instance } = await this.command({ op: 'version' });
    life.throwIfAborted();
    const { makeDocumentApi } = await import('../model/api');
    const api = makeDocumentApi(instance, command => {
      life.throwIfAborted();
      return this.request('documentCall', documentArguments(command));
    }, (source, signal, options) => {
      life.throwIfAborted();
      return this.capturePicture(source, signal, options);
    });
    const planned = await api.plan(xml);
    if (!planned.ok) return { ok: false, failure: planned.failure ?? 'edit plan failed', errors: planned.errors ?? [] };
    const { ops, expect_version, aliases, summary } = planned.plan;
    const tx = { actor: 'model', ts: Date.now(), label: label ?? summary[0] ?? 'edit', ops };
    const applied = await api.apply(tx, expect_version);
    if (!applied.ok) return { ok: false, failure: applied.errors?.map(e => e.message).join('; ') || 'edit rejected', errors: applied.errors ?? [] };
    return { ok: true, version: applied.version, aliases, summary, solver: applied.solver };
  }

  replaceSelection(nodes: string[]) {
    const items_json = JSON.stringify(nodes.map(node => ({ node })));
    return this.command({ op: 'select', items_json, mode: 'replace' });
  }

  /** Checked, named payloads at the shell boundary; positional FFI stays here. */
  async command<C extends DocumentCommand>(command: C): Promise<ReplyOf<C>> {
    return JSON.parse(await this.request('documentCall', documentArguments(command)));
  }

  /** Link two pictures (ECM §7.2). A merge question is kept in `question`
   *  for the dialog and returned; answer it by calling again with `keep`. */
  async link(a: string, b: string, keep = ''): Promise<any> {
    const generation = this.generation;
    const r = await this.command({ op: 'link', a: a, b: b, keep: keep, actor: 'human' });
    if (generation === this.generation) this.question = r.question ? { ...r.question, aNode: a, bNode: b } : null;
    return r;
  }

  private refreshCounterparts() {
    this.stopCounterparts?.();
    this.stopCounterparts = null;
    const node = this.selection[0];
    this.counterparts = { entity: null, figures: [] };
    if (node) this.stopCounterparts = this.subscribe<typeof this.counterparts>({ op: 'counterparts', node }, result => { this.counterparts = result; });
  }

  /** Give a new engine its document, which starts empty (no demo precedes
   *  a scope). The first time on a page: the scope the URL names, or on an
   *  unsaved page the demo and the benchmarks' compositions.
   *  After a settings restart: the scope reopened from storage, or what
   *  the old engine held (`carryOver`). */
  private async startDocument() {
    const first = !this.booted;
    this.booted = true;
    const q = new URLSearchParams(location.search);
    // An engine that already holds a document (the native engine across a
    // webview reload) keeps it.
    const demo = async () => {
      if ((await this.refreshCompositions()).some(c => !c.session)) return false;
      await this.load(await demoDocument());
      await this.settled();
      return true;
    };
    if (this.scopes) {
      if (!first) return this.scopes.reopen();
      // Boot (scopes.md D11, §10.2): open the scope the URL names
      // (route.ts); one that no longer exists goes back to the scopes
      // page. `&export` downloads it once open (the scopes page's Export,
      // for a scope whose log needs replaying). Read before the boot
      // rewrites the address to the open scope.
      const file = takeOpeningFile();
      if (file) {
        try { await this.scopes.boot({ file }); return; }
        catch (error) {
          await this.scopes.boot({ create: 'empty' });
          this.openProblem = openProblem(error);
          return;
        }
      }
      const exporting = q.has('export');
      const wanted = target();
      const r = await this.scopes.boot(wanted).catch(async error => {
        // A shared document's address, for someone who may not open it. A
        // document kept here fails for its own reasons, which the page says.
        const elsewhere = 'open' in wanted && !this.scopes!.active && !await this.scopes!.has(wanted.open);
        const who = elsewhere ? await account() : undefined;
        if (who === undefined) {
          this.openProblem = openProblem(error);
          throw error;
        }
        if (!who) return 'signed out' as const;
        // The socket only says that joining failed; the document says why.
        const id = (wanted as { open: string }).open;
        const schema = await sharedSchema(id).catch(() => undefined);
        if (schema === null) return 'missing' as const;
        this.openProblem = schema !== undefined && schema !== (await this.scopes!.info()).schema ? OTHER_VERSION : openProblem(error);
        throw error;
      });
      if (r === 'signed out') { location.replace(signInUrl()); return; }
      if (r === 'missing') location.replace(scopesUrl());
      else if (exporting) await this.download();
      else if (q.has('duplicate')) await this.scopes.duplicate();
      return;
    }
    if (this.carried !== null) {
      const text = this.carried;
      this.carried = null;
      await this.load(text);
    } else if (await demo()) {
      // The benchmarks (`?stress=N`, `?meters=N`) add their composition to
      // the demo, once per page; their tabs are in the default layout.
      const shapes = Number(q.get('stress'));
      if (first && shapes > 0) await this.command({ op: 'stress', shapes: shapes });
      const meters = Number(q.get('meters'));
      if (first && meters > 0) await this.command({ op: 'meters', n: meters });
    }
    let saved: string | null = null;
    try {
      saved = q.get('layout') === 'default' ? null : localStorage.getItem(PAGE_LAYOUT_KEY);
    } catch {
      // storage unavailable: the default layout
    }
    await this.documentOpened({ key: 'page', saved });
  }

  /** The document is in the engine: refresh the composition list (so no
   *  view briefly reads as missing), then tell the dock. */
  private async documentOpened(opened: OpenedDocument) {
    await this.settled();
    await this.refreshCompositions();
    this.openedDocument = opened;
    void this.imageAssets.sync();
    // For drivers (run-iron's `ready`): the document is in.
    (globalThis as any).__documentOpened = opened.key;
    for (const watcher of this.openedWatchers) watcher(opened);
  }

  /** Wait until a load the engine is holding for its next frame is in. */
  private readonly scopeWaiters = new Set<() => void>();
  private async settled() {
    // Subscribe before asking so a frame finishing during the RPC cannot be lost.
    const session = this.generation;
    const { promise, resolve } = Promise.withResolvers<void>();
    this.scopeWaiters.add(resolve);
    const timeout = setTimeout(resolve, 15000);
    try {
      if ((await this.command({ op: 'scope_log', since: Number.MAX_SAFE_INTEGER })).pending) {
        await promise;
        if (this.generation !== session) throw new Error('session disposed');
        if ((await this.command({ op: 'scope_log', since: Number.MAX_SAFE_INTEGER })).pending)
          throw new Error('The engine did not install the document');
      }
    } finally {
      clearTimeout(timeout);
      this.scopeWaiters.delete(resolve);
    }
  }

  /** Call `fn` with each document the dock should lay out: now, if one is
   *  open, and at every later open or scope switch. */
  onDocumentOpened(fn: (opened: OpenedDocument) => void): () => void {
    this.openedWatchers.add(fn);
    if (this.openedDocument) fn(this.openedDocument);
    return () => this.openedWatchers.delete(fn);
  }

  /** Keep the dock's layout with the open document: the scope's
   *  `workspace.json`, or browser storage on an unsaved page. */
  writeWorkspace(key: string, json: string) {
    if (key === 'page') {
      try { localStorage.setItem(PAGE_LAYOUT_KEY, json); } catch { /* this session only */ }
    } else if (this.scopes?.state().current?.id === key) {
      void this.scopes.saveWorkspace(json).catch(e => console.warn('[scopes] layout not saved', e));
    }
  }

  /** The open scope's saved chats (`chats.json`); null with no scope (an
   *  unsaved page keeps its chats in memory only). */
  readChats(): Promise<{ id: string; json: string | null } | null> {
    return this.scopes?.readChats() ?? Promise.resolve(null);
  }

  /** Keep chats with scope `id` (ignored once another scope is open). */
  saveChats(id: string, json: string): Promise<void> {
    return this.scopes?.saveChats(id, json) ?? Promise.resolve();
  }

  /** Forget the open document's saved layout (Reset layout). */
  forgetWorkspace(key: string) {
    if (key === 'page') {
      try { localStorage.removeItem(PAGE_LAYOUT_KEY); } catch { /* nothing saved */ }
    }
  }

  private watchCompositionList() {
    this.stopCompositions?.();
    this.stopCompositions = this.subscribe<CompositionEntry[]>({ op: 'compositions' }, list => this.setCompositions(list));
  }

  private setCompositions(list: CompositionEntry[]) {
    this.compositions = list;
    this.compositionsKnown = true;
    for (const watcher of this.compositionWatchers) watcher(list);
  }

  /** Read the composition list now, rather than at the next change. */
  async refreshCompositions(): Promise<CompositionEntry[]> {
    const list = await this.command({ op: 'compositions' });
    this.setCompositions(list);
    return list;
  }

  /** Call `fn` whenever the composition list changes (a composition made,
   *  renamed or deleted, a scope switched). */
  watchCompositions(fn: (list: CompositionEntry[]) => void): () => void {
    this.compositionWatchers.add(fn);
    return () => this.compositionWatchers.delete(fn);
  }

  /** Returns true if the message was one of ours. */
  /** Bold, italic, underline or strikethrough on the selected characters
   *  of the canvas text edit (the engine decides on or off). */
  textToggle(what: 'bold' | 'italic' | 'underline' | 'strike') {
    this.post?.({ ty: 'textToggle', what });
  }

  fontsLoaded(families: string[], pending = 0) {
    this.captureFonts.update(pending, families);
    this.loadedFonts = [...new Set([...this.loadedFonts, ...families])];
  }

  handleMessage(data: UiEvent): boolean {
    if (!this.post || data.sessionId !== this.sessionId) return false;
    switch (data?.ty) {
      case 'selection':
        this.selection = (data.list ?? []).map(String);
        void this.refreshCounterparts();
        return true;
      case 'hover':
        this.hovered = (data.list ?? []).map(String);
        return true;
      case 'enginePrepared':
        this.subscriptions.start();
        this.watchCompositionList();
        if (!this.sessionStarted) {
          this.sessionStarted = true;
          void this.startDocument().catch(e => { console.error('[boot] the document did not open', e); this.error = String(e); });
        }
        return true;
      case 'presence':
        this.scopes?.sendPresence(data.frame);
        return true;
      case 'peers':
        this.peers = { clients: data.clients, following: data.following };
        return true;
      case 'imageNeeded':
        void this.imageAssets.hydrateHash(data.hash);
        return true;
      case 'scopeReady':
        for (const ready of this.scopeWaiters) ready();
        this.scopes?.ready();
        return true;
      case 'motion':
        this.motion = data.motion as 'drag' | 'play' | null;
        return true;
      case 'stateChanged': {
        if (data.reset) this.replaceDocument();
        if (data.reset) this.documentEpoch++;
        this.version = data.version;
        this.sessionVersion = data.sessionVersion;
        this.resolvedVersion = data.resolvedVersion;
        this.canUndo = data.canUndo;
        this.canRedo = data.canRedo;
        this.scopes?.changed(data.version);
        this.subscriptions.invalidate(data);
        if (data.reset) {
          this.imageAssets.reset();
          if (this.openedDocument) void this.imageAssets.sync();
        }
        return true;
      }
      case 'documentChanged': {
        this.version = data.version;
        this.scopes?.changed(data.version);
        return true;
      }
      case 'documentSaved':
      case 'documentLoaded':
      case 'documentView':
      case 'documentCall':
      case 'solveBench': {
        if (data.ack === 'applied') this.subscriptions.applied();
        this.pending.settle(data.requestId, data.sessionId, 'text' in data ? data.text : undefined, 'error' in data ? data.error : undefined);
        return true;
      }
      default:
        return false;
    }
  }

  dispose() {
    this.replaceDocument();
    for (const wake of this.scopeWaiters) wake();
    this.scopeWaiters.clear();
    this.captureFonts = new CaptureFonts();
    this.post = null;
    this.pending.dispose();
    this.stopCounterparts?.();
    this.stopCounterparts = null;
    this.stopCompositions?.();
    this.stopCompositions = null;
    this.compositionsKnown = false;
    this.subscriptions.dispose();
    this.canUndo = false;
    this.canRedo = false;
    this.selection = [];
    this.hovered = [];
    this.counterparts = { entity: null, figures: [] };
    this.question = null;
    this.view = '';
    this.viewGeneration++;
    this.counterpartGeneration++;
    this.generation++;
    this.imageAssets.reset();
  }

  async frameTrace(action: "start" | "detail" | "read" | "stop", owner: string) {
    return JSON.parse(await this.request("documentCall", {fn: "frame_trace", args: [action, owner]}));
  }

  private request<T extends ClientRequest['ty']>(ty: T, payload: RequestPayload<T>): Promise<any> {
    if (!this.post) return Promise.reject(new Error('no session'));
    return this.pending.request((requestId, sessionId) => this.post!({ ty, requestId, sessionId, ...payload } as UiRequest), 15000);
  }

  async refresh(): Promise<void> {
    const generation = ++this.viewGeneration;
    try {
      const view = await this.request('documentView', {
        query: { scope: null, fidelity: this.fidelity, depth: this.depth },
      });
      if (generation === this.viewGeneration) { this.view = view; this.error = ''; }
    } catch (e) {
      if (generation === this.viewGeneration) this.error = String(e);
    }
  }

  /** Load `text` into the next app once it is up (`null`: start fresh). */
  carryOver(text: string | null): void {
    this.carried = text;
  }

  save(): Promise<string> {
    return this.request('documentSave', {});
  }

  async load(text: string): Promise<void> {
    const generation = this.generation;
    try {
      await this.request('documentLoad', { text });
      if (generation === this.generation) this.error = '';
    } catch (e) {
      if (generation === this.generation) this.error = String(e);
      throw e;
    }
  }

  private async portableFile() {
    if (this.scopes) return this.scopes.exportFile();
    const snapshot = await this.save();
    const hashes = await this.command({ op: 'image_assets', snapshot });
    return { name: 'iron-document', contents: await packScopeFile(snapshot, hashes, hash => this.imageAssets.read(hash)) };
  }

  /** Save to a download, named after the open scope (Export in the scope
   *  menu), or iron-document.json on an ephemeral page. */
  async download(): Promise<void> {
    const { name, contents } = await this.portableFile();
    const json = typeof contents === 'string';
    const url = URL.createObjectURL(json ? new Blob([contents], { type: 'application/json' }) : contents);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${name.replace(/[^\w.-]+/g, '-') || 'iron-document'}.${json ? 'json' : 'iron'}`;
    a.click();
    URL.revokeObjectURL(url);
  }

  /** Open a saved document, or import an .svg into the view as a paste. */
  async openFile(file: File): Promise<void> {
    if (file.name.toLowerCase().endsWith('.svg') || file.type === 'image/svg+xml') {
      await this.importSvg(await file.text());
      return;
    }
    // A saved document opens as a new scope (scopes.md D4).
    if (this.scopes) await this.scopes.importFile(file, file.name.replace(/\.(json|iron)$/i, ''));
    else {
      const { document, images } = await unpackScopeFile(file);
      checkImages(await this.command({ op: 'image_assets', snapshot: document }), images);
      for (const bytes of images.values()) await this.imageAssets.store(bytes);
      await this.load(document);
    }
  }
}
