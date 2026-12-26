/**
 * One headless Chrome page, driven over HTTP: the benchmark harness and the
 * MCP server (mcp-server.ts) share it (plans/specs/code-model-experiment.md §4).
 *
 *   bun page-host.ts --url <page> --port 5199      (standalone, for poking)
 *
 * POST /eval   { js }                -> { ok, value | error }   (an async expression or a function body)
 * POST /shot   { path, clip? }       -> { ok, path }
 * POST /mouse  { steps: [...] }      -> { ok, frames }          (move/down/up/click/wait/key)
 * POST /goto   { url }               -> { ok }
 * GET  /logs                         -> { logs, errors }        (and clears them)
 */
import { chromium, type Browser, type Page } from "playwright-core";

const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

export type MouseStep =
  | { t: "move"; x: number; y: number; steps?: number }
  | { t: "down" } | { t: "up" }
  | { t: "click"; x: number; y: number }
  /** A click paced so press and release land in different frames (the pen's points). */
  | { t: "pclick"; x: number; y: number }
  | { t: "dblclick"; x: number; y: number }
  | { t: "wait"; ms: number }
  | { t: "key"; key: string }
  | { t: "type"; text: string }
  | { t: "drag"; from: [number, number]; to: [number, number]; steps?: number; ms?: number };

export class PageHost {
  browser!: Browser;
  page!: Page;
  logs: string[] = [];
  errors: string[] = [];
  /** Set by ironStudy: shots without a clip show only this element (the viewer). */
  studyPanel = "";

  static async launch(opts: { url?: string; size?: string; gpu?: boolean } = {}): Promise<PageHost> {
    const h = new PageHost();
    const gpu = opts.gpu ?? !process.env.SWIFTSHADER;
    h.browser = await chromium.launch({
      executablePath: CHROME,
      headless: !process.env.HEADED,
      args: gpu
        ? ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist", "--no-sandbox"]
        : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist", "--no-sandbox"],
    });
    const [size, dpr] = (opts.size ?? "1600x1000@1").split("@");
    const [w, hh] = size.split("x").map(Number);
    h.page = await h.browser.newPage({ viewport: { width: w, height: hh }, deviceScaleFactor: Number(dpr ?? 1) });
    h.page.on("pageerror", (e) => h.errors.push(String(e)));
    h.page.on("console", (m) => {
      const t = m.text().replace(/%c/g, "").replace(/ color:.*$/s, "").trim();
      // The agent host (port 4319) and accounts (a server's, not Vite's) are optional, and say nothing of the page.
      const host = /:4319\b|\/api\/me$/.test(m.location().url + (m.location().url.endsWith("/api/me") ? "" : t));
      if (m.type() === "error" && !host) h.errors.push(t);
      h.logs.push(t);
      if (h.logs.length > 2000) h.logs.splice(0, 1000);
    });
    if (opts.url) await h.goto(opts.url);
    return h;
  }

  /** Sign in as the tests' one user where the server has accounts. It allows
   *  few sign-ups from one address. */
  async signIn() {
    const user = { username: "smoke", password: "correct horse battery" };
    await this.page.evaluate(async (user) => {
      if ((await fetch("/api/me")).status !== 401) return;
      const send = (path: string) => fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(user) });
      if (!(await send("/auth/login")).ok && !(await send("/auth/signup")).ok && !(await send("/auth/login")).ok) throw new Error("Could not sign in");
    }, user);
    // The question itself is refused, and the browser logs that.
    this.errors = this.errors.filter((e) => !/status of (401|409)/.test(e));
  }

  /** The server's answer to this page's user, without the page. */
  async get(url: URL | string) {
    const r = await this.page.context().request.get(String(url), { timeout: 5000 });
    return new Response(await r.text(), { status: r.status() });
  }

  async goto(url: string, ready = "") {
    await this.page.goto(url);
    if (ready) await this.page.waitForFunction(ready, null, { timeout: 120_000 });
  }

  /**
   * Iron as the benchmark's person sees it, on equal terms with the HTML arm's
   * 1600×1000 window (BL-12): the window grows until the viewer panel itself is
   * `w`×`h`, and the overlays drawn over the study (the tools toolbar, the
   * composition settings button) are hidden. Tools stay on their keys. Shots
   * then show the viewer alone, as the HTML arm's show its page.
   */
  async ironStudy(w = 1600, h = 1000) {
    this.studyPanel = '[data-panel-id="viewer"]';
    await this.page.addStyleTag({ content: `[role="toolbar"][aria-label="Tools"], .settings.canvas-ui { display: none !important; }` });
    const rect = () => this.page.evaluate(() => { const r = document.querySelector('[data-panel-id="viewer"]')!.getBoundingClientRect(); return [r.width, r.height]; });
    for (let i = 0; i < 9; i++) {
      const [vw, vh] = await rect();
      if (Math.abs(vw - w) <= 2 && Math.abs(vh - h) <= 2) return; // panels split by ratio round to a pixel or two
      const s = this.page.viewportSize()!;
      await this.page.setViewportSize({ width: Math.round(s.width + w - vw), height: Math.round(s.height + h - vh) });
      await this.page.waitForTimeout(400);
    }
    const [vw, vh] = await rect();
    if (Math.abs(vw - w) > 2 || Math.abs(vh - h) > 2) throw new Error(`viewer is ${vw}×${vh}, not ${w}×${h}`);
  }

  /** Evaluate an expression or a function body (async allowed) in the page. */
  async eval(js: string): Promise<unknown> {
    const body = /\breturn\b/.test(js) || /;\s*\S/.test(js.trim().replace(/;\s*$/, "")) ? js : `return (${js});`;
    return this.page.evaluate(`(async () => { ${body} })()`);
  }

  async shot(path: string, clip?: { x: number; y: number; width: number; height: number }, fullPage = false) {
    if (!clip && !fullPage && this.studyPanel) clip = (await this.page.locator(this.studyPanel).boundingBox()) ?? undefined;
    await this.page.screenshot({ path, fullPage, ...(clip ? { clip } : {}) });
    return path;
  }

  /** Mouse and key steps; a drag samples the page's frame times while it moves. */
  async mouse(steps: MouseStep[]): Promise<{ frames: number[] }> {
    const m = this.page.mouse;
    let frames: number[] = [];
    for (const s of steps) {
      switch (s.t) {
        case "move": await m.move(s.x, s.y, { steps: s.steps ?? 1 }); break;
        case "down": await m.down(); break;
        case "up": await m.up(); break;
        case "click": await m.click(s.x, s.y); break;
        case "pclick":
          await m.move(s.x, s.y);
          await this.page.waitForTimeout(150);
          await m.down();
          await this.page.waitForTimeout(80);
          await m.up();
          await this.page.waitForTimeout(150);
          break;
        case "dblclick": await m.dblclick(s.x, s.y); break;
        case "wait": await this.page.waitForTimeout(s.ms); break;
        case "key": await this.page.keyboard.press(s.key); break;
        case "type": await this.page.keyboard.type(s.text); break;
        case "drag": {
          const n = s.steps ?? 20;
          const per = (s.ms ?? 600) / n;
          await this.page.evaluate(() => {
            const w = window as any;
            w.__benchFrames = [];
            let last = performance.now();
            const tick = (t: number) => { w.__benchFrames.push(t - last); last = t; if (w.__benchFrames.length < 600 && w.__benchOn) requestAnimationFrame(tick); };
            w.__benchOn = true;
            requestAnimationFrame(tick);
          });
          await m.move(s.from[0], s.from[1]);
          await m.down();
          for (let i = 1; i <= n; i++) {
            await m.move(s.from[0] + ((s.to[0] - s.from[0]) * i) / n, s.from[1] + ((s.to[1] - s.from[1]) * i) / n);
            await this.page.waitForTimeout(per);
          }
          await m.up();
          frames = await this.page.evaluate(() => { const w = window as any; w.__benchOn = false; return (w.__benchFrames as number[]).slice(1); });
          break;
        }
      }
    }
    return { frames };
  }

  takeLogs() {
    const out = { logs: this.logs, errors: this.errors };
    this.logs = [];
    this.errors = [];
    return out;
  }

  close() { return this.browser.close(); }

  /** Serve this page over HTTP for another process (the MCP server). */
  serve(port: number) {
    return Bun.serve({
      port,
      idleTimeout: 255,
      fetch: async (req) => {
        const url = new URL(req.url);
        const body = req.method === "POST" ? await req.json().catch(() => ({})) : {};
        const json = (v: unknown) => Response.json(v);
        try {
          switch (url.pathname) {
            case "/eval": return json({ ok: true, value: await this.eval(body.js) });
            case "/shot": return json({ ok: true, path: await this.shot(body.path, body.clip, !!body.full) });
            case "/mouse": return json({ ok: true, ...(await this.mouse(body.steps)) });
            case "/goto": await this.goto(body.url, body.ready ?? ""); return json({ ok: true });
            case "/logs": return json(this.takeLogs());
          }
          return new Response("not found", { status: 404 });
        } catch (e) {
          return json({ ok: false, error: e instanceof Error ? e.message : String(e) });
        }
      },
    });
  }
}

if (import.meta.main) {
  const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
  const host = await PageHost.launch({ url: arg("--url"), size: arg("--size", "1600x1000@1") });
  host.serve(Number(arg("--port", "5199")));
  console.log(`page host on :${arg("--port", "5199")}`);
}
