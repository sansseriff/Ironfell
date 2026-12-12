/**
 * Build (or refresh) the optical workbench in a running Iron, then check it.
 *
 *   bun run.ts                         launch headless Chrome on Vite (:5173), build, check, shoot
 *   bun run.ts --host http://localhost:5199   use a page-host server already running (code-bench/page-host.ts)
 *   bun run.ts --update                replace the models' sources in place, keep sliders and drags
 *   bun run.ts --check                 only report the models' status and the focus verdict
 *   bun run.ts --print [--update]      print the iron_run script instead of running it
 *   bun run.ts --page new|<id>         build on a new page or a given one (default: the empty page named main)
 *   bun run.ts --shot out.png          where the screenshot goes (default /tmp/optical-workbench.png)
 *
 * URL= picks another app URL; HEADED=1 shows the browser.
 */
import { buildScript, checkScript, updateScript } from "./build";

const argv = process.argv.slice(2);
const flag = (name: string) => argv.includes(`--${name}`);
const opt = (name: string) => { const i = argv.indexOf(`--${name}`); return i >= 0 ? argv[i + 1] : undefined; };

const mode = flag("check") ? "check" : flag("update") ? "update" : "build";
const script = mode === "check" ? checkScript() : mode === "update" ? updateScript() : buildScript({ page: opt("page") as any });
if (flag("print")) {
  console.log(script);
  process.exit(0);
}

const url = process.env.URL ?? "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const host = opt("host");
const shotPath = opt("shot") ?? "/tmp/optical-workbench.png";

type Evaluator = { eval(js: string): Promise<unknown>; shot(path: string): Promise<unknown>; close(): Promise<unknown> };

async function connect(): Promise<Evaluator> {
  if (host) {
    const post = async (path: string, body: unknown) => {
      const r = await fetch(`${host}${path}`, { method: "POST", body: JSON.stringify(body) });
      const j = (await r.json()) as { ok: boolean; value?: unknown; error?: string };
      if (!j.ok) throw new Error(j.error ?? `page-host ${path} failed`);
      return j.value;
    };
    return { eval: (js) => post("/eval", { js }), shot: (path) => post("/shot", { path }), close: async () => {} };
  }
  const { PageHost } = await import("../../code-bench/page-host");
  const h = await PageHost.launch({ url, size: "1600x1000@1" });
  // The document must be open before building, or the build is lost (kernel-latency.ts).
  await h.page.waitForSelector(".loading", { state: "detached", timeout: 120_000 });
  await h.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, undefined, { timeout: 120_000 });
  await Bun.sleep(500);
  await h.ironStudy(1600, 1000); // the viewer at 1600 × 1000, the page's size; shots show the viewer alone
  return { eval: (js) => h.eval(js), shot: (path) => h.shot(path), close: () => h.close() };
}

const run = (e: Evaluator, src: string) => e.eval(`return await window.__iron.code.run(${JSON.stringify(src)})`) as Promise<any>;

const e = await connect();
try {
  const r = await run(e, script);
  if (!r?.ok) throw new Error(`script failed: ${r?.error ?? JSON.stringify(r)}\n${(r?.logs ?? []).join("\n")}`);
  console.log(JSON.stringify(r.returned, null, 1));
  if (mode !== "check") {
    await Bun.sleep(1000); // let the models settle and the 3D view frame its content
    const c = await run(e, checkScript());
    console.log(JSON.stringify(c.returned, null, 1));
    const bad = (c.returned?.models ?? []).filter((m: any) => m.missing || m.status !== "ready");
    await e.shot(shotPath);
    console.log(`screenshot: ${shotPath}`);
    if (bad.length) {
      console.error(`not ready: ${bad.map((m: any) => m.name).join(", ")}`);
      process.exitCode = 1;
    }
  }
} finally {
  await e.close();
}
