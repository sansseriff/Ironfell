import type { UiEvent } from './runtime/protocol';
import { isNativeHost } from './runtime/native_host';
import { pixelRatio, watchPixelRatio } from './runtime/settings.svelte';
import { onThemeChange, theme } from './runtime/theme.svelte';
import { SessionAdapter, type RuntimeMode, type PanelRectMsg } from './runtime/session_adapter';
import { InputManager } from './runtime/input_manager';
import { canUseWebGpu, chooseBackend, type Backend } from './runtime/backend_policy';
import { DocumentClient } from './runtime/document_client.svelte';
import { copied, setSelectionCount } from './runtime/clipboard';
import { applyCursor } from './cursors';
import { TextInputMirror } from './runtime/text_input';
import { setViewKeys } from './runtime/tool_keys';
import { problems } from './runtime/problems.svelte';
import { controlState, commandFailure, setRegistry, setViewCommands, type CommandSpec } from './runtime/commands.svelte';

interface PanelEntry {
  id: string;
  kind: string;
  composition: string;
  el: HTMLElement;
  ro: ResizeObserver;
  /** The rect last sent, and to which session: an unchanged rect is not
   *  sent again (a resize re-measures every frame), but a new session gets
   *  every rect. */
  sent?: { session: SessionAdapter; key: string };
}

/**
 * Owns the single full-window canvas, the render session (worker or main thread),
 * and the registry of Bevy panels (DOM placeholder divs whose rects are mirrored
 * to camera viewports / vello regions in Rust).
 *
 * Layout is strictly DOM -> Bevy: the browser lays panels out, we measure and post.
 */
/**
 * WebGL2 capability probe.
 *
 * Deliberately runs against a throwaway canvas: `getContext()` permanently binds
 * a context type to a canvas, and a canvas that already has one can no longer be
 * handed to `transferControlToOffscreen()`. Probing the real canvas would
 * therefore break the worker handoff it is meant to guard.
 */
function hasWebGL2(): boolean {
  try {
    return !!document.createElement("canvas").getContext("webgl2");
  } catch {
    return false;
  }
}

/** The least time between two canvas resizes while the window is resized
 *  (web: a resize reconfigures the worker's canvas; native follows every
 *  frame, `handleWindowResize`). */
const RESIZE_INTERVAL_MS = 100;

export class PanelManager {
  private session: SessionAdapter | null = null;
  private mode: RuntimeMode = 'worker';
  private canvas: HTMLCanvasElement | null = null;
  private input = new InputManager({ enableRaw: true, onMenu: (client, canvas) => this.docClient.openMenu(client, canvas) });
  // Canvas text editing's keystrokes (runtime/text_input.ts).
  private textInput: TextInputMirror | null = null;
  /** Save, load, and views of the authored document. Reactive; the shell binds to it. */
  readonly docClient = new DocumentClient();
  private panels = new Map<string, PanelEntry>();
  private windowResizeHandler: (() => void) | null = null;
  private stopWatchingRatio: (() => void) | null = null;
  private stopWatchingTheme: (() => void) | null = null;

  public onInitialized: (() => void) | null = null;
  /** The engine's renderer stopped (`renderLost`): the GPU device was lost
   *  or wgpu reported an error. The document is still in the engine. */
  public onRenderLost: ((kind: string, error: string) => void) | null = null;
  /** Window resizes, throttled (`handleWindowResize`): the interval's
   *  timer, and whether a resize arrived that the canvas has not had. */
  private resizeTimer: ReturnType<typeof setTimeout> | null = null;
  private resizeOwed = false;

  // UI flags (mirrored into the svelte controller)
  isInitialized = false;
  loadingInProgress = false;
  backendSupported = true;
  showBackendWarning: 'WebGPU' | 'WebGL2' | null = null;
  /** Which graphics build is loaded. Resolved during `boot`. */
  backend: Backend = 'webgl2';

  getMode(): RuntimeMode { return this.mode; }

  /** Boot the app on the given full-window canvas. Called once on App mount. */
  async boot(canvas: HTMLCanvasElement, mode: RuntimeMode = 'worker'): Promise<void> {
    this.mode = isNativeHost() ? 'native' : mode;
    this.canvas = canvas;

    this.backend = isNativeHost() ? 'webgl2' : await chooseBackend();
    console.log(`[gfx] engine: ${__IRON_ENGINE__}, backend: ${this.backend}`);
    if (!isNativeHost() && (this.backend === 'webgpu' ? !await canUseWebGpu() : !hasWebGL2())) {
      this.backendSupported = false;
      this.showBackendWarning = this.backend === 'webgpu' ? 'WebGPU' : 'WebGL2';
      return;
    }

    this.loadingInProgress = true;
    this.sizeCanvasBackingStore();
    this.startSession();

    if (!this.windowResizeHandler) {
      this.windowResizeHandler = () => this.handleWindowResize();
      window.addEventListener('resize', this.windowResizeHandler, { passive: true });
      this.stopWatchingRatio = watchPixelRatio(() => this.refreshPixelRatio());
      this.stopWatchingTheme = onThemeChange((dark) => {
        if (this.session?.isPrepared()) this.session.post({ ty: 'theme', dark });
      });
    }
  }

  /** Register a Bevy panel placeholder. Safe to call before or after boot. */
  registerPanel(id: string, kind: string, el: HTMLElement, composition = ""): void {
    this.unregisterPanel(id);
    const ro = new ResizeObserver(() => this.postPanelRect(id));
    ro.observe(el);
    this.panels.set(id, { id, kind, composition, el, ro });
    this.postPanelRect(id);
  }

  unregisterPanel(id: string): void {
    const entry = this.panels.get(id);
    if (!entry) return;
    entry.ro.disconnect();
    this.panels.delete(id);
    this.session?.despawnPanel(id);
  }

  /** Re-measure and re-post every panel rect (SplitPane drags, late layout, etc.). */
  syncAllPanels(): void {
    for (const id of this.panels.keys()) {
      this.postPanelRect(id);
    }
  }

  /** Tear down the current session and start a fresh one in the other mode. */
  async switchMode(mode: RuntimeMode): Promise<void> {
    if (mode === this.mode) return;
    await this.restart(mode);
  }

  /**
   * Tear down the session and start a fresh one, in `mode`, reading the
   * settings again (render scale, renderer). The canvas element is replaced:
   * a transferred (or GPU-bound) canvas can't be reused.
   */
  async restart(mode: RuntimeMode = this.mode): Promise<void> {
    if (!this.canvas) {
      this.mode = isNativeHost() ? 'native' : mode;
      return;
    }

    this.loadingInProgress = true;
    this.isInitialized = false;
    this.mode = isNativeHost() ? 'native' : mode;

    // 1. Detach input from the old canvas.
    this.input.dispose();
    this.docClient.dispose();
    this.textInput?.dispose();
    this.textInput = null;

    // 2. Dispose old session (stops RAF; main mode releases the Bevy app; worker terminates).
    this.session?.dispose();
    this.session = null;

    // 3. Replace the canvas element.
    this.canvas = this.recreateCanvas(this.canvas);
    this.sizeCanvasBackingStore();

    // 4. Fresh session; enginePrepared will resync sizes, panels, and input.
    this.startSession();
  }

  dispose(): void {
    this.input.dispose();
    this.docClient.dispose();
    this.textInput?.dispose();
    this.textInput = null;
    this.session?.dispose();
    this.session = null;
    if (this.resizeTimer !== null) {
      clearTimeout(this.resizeTimer);
      this.resizeTimer = null;
    }
    this.resizeOwed = false;
    if (this.windowResizeHandler) {
      window.removeEventListener('resize', this.windowResizeHandler);
      this.windowResizeHandler = null;
    }
    this.stopWatchingRatio?.();
    this.stopWatchingRatio = null;
    this.stopWatchingTheme?.();
    this.stopWatchingTheme = null;
    for (const entry of this.panels.values()) entry.ro.disconnect();
    this.panels.clear();
    this.isInitialized = false;
  }

  start() { this.session?.start(); }
  stop() { this.session?.stop(); }

  private startSession(): void {
    const session = new SessionAdapter(this.mode);
    this.session = session;
    session.onMessage((data) => { if (this.session === session) this.handleSessionMessage(data); });
    this.docClient.init(data => session.post(data), session.id);
    session.attachCanvas(this.canvas!, this.backend);
    if (this.session !== session) return;
    session.resizeCanvas(...this.canvasPhysicalSize(), pixelRatio());
    this.syncAllPanels();

    // Perf-grid cadence probe controls (see runtime/cadence_probe.ts).
    // __probe() logs stats for the recent frames; __probeReset() clears the buffer.
    (window as any).__probe = () => this.session?.post({ ty: 'probeStats' });
    (window as any).__probeReset = () => this.session?.post({ ty: 'probeReset' });
    // Destroys the GPU device, to try the renderer's recovery (render_loss.rs).
    (window as any).__loseDevice = () => this.session?.post({ ty: 'loseDevice' });
  }

  private handleSessionMessage(data: UiEvent): void {
    switch (data?.ty) {
      case 'enginePrepared':
        this.docClient.handleMessage(data);
        this.isInitialized = true;
        this.loadingInProgress = false;
        // Deterministic post-init sync: canvas size + all panel rects (the session
        // flushed its own coalesced state already; re-measure to catch late layout).
        this.sizeCanvasBackingStore();
        this.session?.resizeCanvas(...this.canvasPhysicalSize(), pixelRatio());
        this.syncAllPanels();
        this.session?.post({ ty: 'theme', dark: theme.dark });
        if (this.canvas) {
          this.input.init(this.canvas, {
            post: (payload: any) => this.session?.post(payload),
          });
        }
        // The command registry (commands.rs), for keys and menus.
        void this.docClient.command({ op: 'commands' }).then((list) => setRegistry(list as CommandSpec[])).catch((e) => console.warn('commands:', e));
        if (this.onInitialized) try { this.onInitialized(); } catch { }
        break;
      case 'clipboard':
        copied(data.text ?? '');
        break;
      case 'renderLost':
        console.error(`[gfx] renderer stopped (${data.kind}): ${data.error}`);
        this.onRenderLost?.(data.kind, data.error);
        break;
      case 'runtimeError':
        this.input.dispose();
        this.textInput?.dispose();
        this.textInput = null;
        this.session = null;
        this.isInitialized = false;
        this.docClient.error = data.error;
        this.docClient.dispose();
        this.loadingInProgress = false;
        this.onInitialized?.();
        break;
      case 'tool':
        this.docClient.tool = data.tool as import('./runtime/document_client.svelte').Tool;
        break;
      case 'focus':
        setViewKeys(data.panel, data.keys);
        setViewCommands(data.panel, data.commands);
        this.docClient.focus = { ...this.docClient.focus, [data.panel]: { palette: data.palette, keys: data.keys, commands: data.commands } };
        break;
      case 'menu':
        this.docClient.menuArrived(data.panel, data.items);
        break;
      case 'problems':
        problems.causes = data.causes;
        problems.compositions = data.compositions;
        problems.revision++;
        break;
      case 'controlState':
        commandFailure.current = null;
        controlState.placing = data.placing;
        controlState.visible = data.visible;
        break;
      case 'commandFailed':
        commandFailure.current = { id: data.id, reason: data.reason, at: performance.now() };
        break;
      case 'convertQuestion':
        this.docClient.convertQuestion = data.question;
        break;
      case 'open':
        // A double-click asked to open what a node stands for (its
        // context's `affords.enter="open"`): the view that handles it reads this.
        this.docClient.opened = { panel: data.panel, node: data.node, name: data.name, standsFor: data.stands_for ?? null, at: performance.now() };
        break;
      case 'linkDrop':
        this.docClient.linkDrop = { spec: data.spec, node: data.node, x: data.x, y: data.y };
        break;
      case 'cursor':
        if (this.canvas) applyCursor(this.canvas, data.cursor);
        break;
      case 'textEdit':
        if (this.canvas && !this.textInput) this.textInput = new TextInputMirror(this.canvas, (m) => this.session?.post(m));
        this.textInput?.update(data);
        this.docClient.textEdit = { active: !!data.active, node: data.node ?? '', anchor: data.anchor ?? 0, focus: data.focus ?? 0 };
        break;
      case 'fontsLoaded':
        this.docClient.fontsLoaded(data.families ?? [], data.pending);
        break;
      case 'probeStats':
        (window as any).__lastProbeStats = data.stats;
        console.log(`[cadence probe] mode=${this.mode}`, JSON.stringify(data.stats, null, 2));
        break;
      default:
        // The document client owns document event routing, including new engine events.
        if (data.ty === 'selection') setSelectionCount((data.list ?? []).length);
        this.docClient.handleMessage(data);
        break;
    }
  }

  /**
   * Re-size everything for the current pixel ratio, without a restart: the
   * window moved to a screen of another density, the browser zoomed, or the
   * render scale setting changed. The canvas, every panel rectangle and the
   * app's pointer mapping change together.
   */
  refreshPixelRatio(): void {
    this.applyCanvasSize();
  }

  /**
   * A window resize, at most once per `RESIZE_INTERVAL_MS`, and once more
   * when the size stops changing. A resize rebuilds every window-sized GPU
   * texture and the vector renderer, and an animated one (a browser's tab
   * sidebar collapsing) sends one per frame: ten full-window rebuilds in a
   * fraction of a second were followed by a lost WebGPU device in Helium
   * (2026-11-06). Until the canvas catches up, the browser stretches its
   * last frame, and panel rects wait too (`postPanelRect`), so a panel is
   * never placed outside the canvas the engine still has.
   */
  private handleWindowResize(): void {
    // Native: the host resizes its surface every frame by itself, so the
    // views' positions must follow every frame too, or the canvas lags the
    // HTML while a window is dragged. Once per animation frame, not throttled.
    if (this.mode === 'native') {
      if (this.resizeOwed) return;
      this.resizeOwed = true;
      requestAnimationFrame(() => this.applyCanvasSize());
      return;
    }
    if (this.resizeTimer !== null) {
      this.resizeOwed = true;
      return;
    }
    this.applyCanvasSize();
    this.startResizeInterval();
  }

  private startResizeInterval(): void {
    this.resizeTimer = setTimeout(() => {
      this.resizeTimer = null;
      if (!this.resizeOwed) return;
      // The size the window was left at, or the next step of a resize still
      // under way: another interval follows either way.
      this.applyCanvasSize();
      this.startResizeInterval();
    }, RESIZE_INTERVAL_MS);
  }

  private applyCanvasSize(): void {
    this.resizeOwed = false;
    this.sizeCanvasBackingStore();
    this.session?.resizeCanvas(...this.canvasPhysicalSize(), pixelRatio());
    // Panel placeholders resize with the window; ResizeObserver fires, but re-post
    // anyway so position-only changes are never missed.
    this.syncAllPanels();
  }

  private canvasPhysicalSize(): [number, number] {
    const dpr = pixelRatio();
    const rect = this.canvas?.getBoundingClientRect();
    const w = Math.max(1, Math.round((rect?.width ?? window.innerWidth) * dpr));
    const h = Math.max(1, Math.round((rect?.height ?? window.innerHeight) * dpr));
    return [w, h];
  }

  /**
   * Set the canvas backing-store size directly while we still own the canvas
   * (before transfer / before wgpu binds it). After init, worker mode resizes the
   * OffscreenCanvas inside the worker and main mode resizes it in the adapter.
   */
  private sizeCanvasBackingStore(): void {
    if (!this.canvas) return;
    if (this.session?.isPrepared()) return;
    try {
      const [w, h] = this.canvasPhysicalSize();
      this.canvas.width = w;
      this.canvas.height = h;
    } catch {
      // Canvas already transferred; the session owns sizing now.
    }
  }

  /**
   * A canvas that has been transferred to a worker (or bound to a wgpu surface)
   * cannot be reused for a new context — swap in a fresh element with the same
   * identity and styling.
   */
  private recreateCanvas(old: HTMLCanvasElement): HTMLCanvasElement {
    const fresh = document.createElement('canvas');
    fresh.id = old.id;
    fresh.className = old.className;
    fresh.style.cssText = old.style.cssText;
    if (old.hasAttribute('tabindex')) {
      fresh.setAttribute('tabindex', old.getAttribute('tabindex')!);
    }
    fresh.addEventListener('contextmenu', (e) => e.preventDefault());
    if (old.parentElement) {
      old.parentElement.replaceChild(fresh, old);
    }
    return fresh;
  }

  private postPanelRect(id: string): void {
    const entry = this.panels.get(id);
    if (!entry || !this.session || !this.canvas) return;
    // A window resize is pending; it re-posts every panel with the canvas.
    if (this.resizeOwed) return;
    const dpr = pixelRatio();
    const canvasRect = this.canvas.getBoundingClientRect();
    const rect = entry.el.getBoundingClientRect();
    const msg: PanelRectMsg = {
      id: entry.id,
      kind: entry.kind,
      composition: entry.composition,
      x: Math.max(0, Math.round((rect.left - canvasRect.left) * dpr)),
      y: Math.max(0, Math.round((rect.top - canvasRect.top) * dpr)),
      w: Math.max(1, Math.round(rect.width * dpr)),
      h: Math.max(1, Math.round(rect.height * dpr)),
    };
    const key = `${msg.kind}|${msg.composition}|${msg.x}|${msg.y}|${msg.w}|${msg.h}`;
    if (entry.sent?.session === this.session && entry.sent.key === key) return;
    entry.sent = { session: this.session, key };
    this.session.setPanelViewport(msg);
  }
}
