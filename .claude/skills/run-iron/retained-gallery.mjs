// BASE=http://localhost:5173/Ironfell/ bun .claude/skills/run-iron/retained-gallery.mjs
// Optional DPR=2 SCHEME=dark SHOT_ROOT=/tmp/gallery. Requires Python 3 + Pillow.
// Tests the ordinary iron_engine editor. Inspect the sheet for clipping and missing details.
import { chromium } from "playwright-core";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { execFileSync } from "node:child_process";

const dpr = Number(process.env.DPR || 1);
const scheme = process.env.SCHEME || "light";
const dir = join(process.env.SHOT_ROOT || ".agents/retained-gallery", `${scheme}-${dpr}x`);
mkdirSync(dir, { recursive: true });
const url = new URL("?demo=gallery", process.env.BASE || "http://localhost:5173/Ironfell/");
const expected = [
  "Main", "Scene", "Card", "Pendulum", "Controls", "Optics", "Schematic",
  "Thermal", "Piston", "Components", "Outline", "Data", "Circuit",
  "Oscillator", "Refraction", "Interference", "Wave packet", "Fourier", "Kepler",
  "Lorenz", "Blackbody", "Enzyme", "Pulses", "RC charging", "Rc circuit",
];
const rows = [], errors = [], wasm = [];
let current = "startup";
const fail = message => errors.push(`${current}: ${String(message).slice(0, 600)}`);
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
const report = { engine: "iron_engine", browser: browser.version(), url: url.href, scheme, dpr, wasm, rows, errors };
try {
  const page = await browser.newPage({
    viewport: { width: 1800, height: 1120 }, deviceScaleFactor: dpr, colorScheme: scheme,
  });

  page.on("pageerror", fail);
  page.on("crash", () => fail("page crashed"));
  page.on("console", m => {
    if (m.location().url === "http://127.0.0.1:4319/pair") return; // optional local agent
    // The local Vite server has no account service unless IRON_ROOM_URL is set.
    if (m.location().url === url.origin + "/api/me" && m.text().includes("status of 404")) return;
    if (m.type() === "error" || /panicked at|validation error|GPUValidationError|uncaptured error|device lost|no WebGPU adapter|renderer stopped|rendering error|tessellation failed/i.test(m.text()))
      fail(m.text());
  });
  page.on("response", r => {
    const path = new URL(r.url()).pathname;
    if (path.endsWith("/ironfell_bg.wasm") && r.headers()["content-type"]?.includes("application/wasm")) wasm.push(path);
  });
  await page.goto(url.href);
  await page.waitForFunction(() => window.__iron?.protocolState().version > 0 &&
    window.__dock?.getPanel("circuit"), undefined, { timeout: 60000 });
  const cmd = command => page.evaluate(c => window.__iron.command(c), command);
  report.build = (await cmd({ op: "frame_stats" })).build;
  if (await page.evaluate(() => window.__iron.engine !== "retained") || report.build.profile !== "retained")
    throw Error("Expected retained iron_engine");
  const tabs = await page.evaluate(() => window.__dock.panels
    .filter(p => p.params?.spec?.notation === "composition" &&
      (p.id === "viewer" || p.params.spec.source.startsWith("#")))
    .map(p => ({ panel: p.id, title: p.title, source: p.params.spec.source })));
  for (const name of expected)
    if (!tabs.some(t => t.title === name)) fail("missing " + name);
  for (const { panel, title, source } of tabs) {
    current = title;
    const row = { panel, title, source };
    rows.push(row);
    const clock = fields => cmd({ op: "clock_set", fields: JSON.stringify(fields) });
    let playing = false;
    try {
      await page.evaluate(id => window.__dock.getPanel(id).api.setActive(), panel);
      await page.waitForFunction(async id => {
        const camera = await window.__iron.command({ op: "view_camera", panel: id });
        return camera.ok && (await window.__iron.command({ op: "frame_stats" })).views[id] > 0;
      }, panel, { timeout: 8000 });
      await page.waitForTimeout(550);
      const camera = await cmd({ op: "view_camera", panel });
      if (source.startsWith("#") && camera.composition !== source) fail("wrong composition " + JSON.stringify(camera));
      row.dims = camera.dims;
      const canvas = page.locator(`.canvas-panel[data-panel-id="${panel}"]`);
      await canvas.waitFor({ state: "visible", timeout: 5000 });
      const clip = await canvas.boundingBox();
      if (!clip || clip.width < 300 || clip.height < 200) throw Error("missing canvas area");
      const shot = async suffix => {
        const file = panel + suffix + ".png";
        await page.screenshot({ path: join(dir, file), clip });
        return file;
      };
      row.file = await shot("");
      if (title === "Wave packet") {
        const before = await cmd({ op: "clock_read" });
        if (before.page !== source) throw Error("timeline focused on " + before.page_name);
        if (!(await clock({ playing: true, t: 0 })).ok) throw Error("play failed");
        playing = true;
      }
      if (playing || title === "Lorenz" || title === "Pulses") {
        await page.waitForTimeout(800);
        row.later = await shot("-later");
        if (playing) {
          row.seconds = (await cmd({ op: "clock_read" })).t;
          if (!(row.seconds > 0)) fail("playhead did not advance");
        }
      }
      console.log("iron_engine", title, row.file);
    } catch (e) {
      fail(e);
      if (page.isClosed()) break;
    } finally {
      if (playing) await clock({ playing: false, t: 0 });
    }
  }
  current = "engine";
  if (wasm.length !== 1 || !/\/retained(-small)?\//.test(wasm[0])) fail("unexpected wasm " + wasm);
} catch (e) {
  fail(e);
} finally {
  await browser.close();
}

// Measure the composited browser pixels, excluding canvas edges. A uniform clear
// or a blank sheet on a different background must not count as artwork.
const analyze = String.raw`
import json, sys
from PIL import Image, ImageDraw, ImageChops
rows, dpr = json.load(sys.stdin)
seen, errors = {}, []
sheet = Image.new("RGB", (4*400, 250*((len(rows)+3)//4)), "#202125")
draw = ImageDraw.Draw(sheet)
def pixels(file):
    im = Image.open(file).convert("RGB")
    return im.crop((8,8,im.width-8,im.height-8))
for i,r in enumerate(rows):
    x,y = i%4*400, i//4*250
    name = r["title"]
    draw.text((x+8,y+4), "iron_engine / "+name, fill="white")
    if "file" not in r: continue
    im = pixels(r["file"])
    for file in [r["file"]] + ([r["later"]] if "later" in r else []):
        frame = pixels(file)
        # Count pixels outside the two dominant 5-bit RGB bins.
        bins = frame.point(lambda c: c//8).getcolors(frame.width*frame.height)
        ink = frame.width*frame.height - sum(sorted((n for n,_ in bins),reverse=True)[:2])
        r["ink" if file == r["file"] else "laterInk"] = ink
        if ink < 150*dpr*dpr: errors.append(file+" nearly blank")
    key = hash(im.tobytes())
    if key in seen: errors.append(name+" identical to "+seen[key])
    seen[key] = name
    if "later" in r:
        diff = ImageChops.difference(im,pixels(r["later"])).convert("L")
        r["changed"] = sum(diff.histogram()[12:])
        if r["changed"] < 50*dpr*dpr: errors.append(name+" no visible motion")
    im.thumbnail((384,222))
    sheet.paste(im,(x+(400-im.width)//2,y+22))
sheet.save("contact.png")
print(json.dumps([rows,errors]))
`;
if (rows.length) {
  const [stats, failures] = JSON.parse(execFileSync("python3", ["-c", analyze], {
    cwd: dir, input: JSON.stringify([rows, dpr]), encoding: "utf8",
  }));
  report.rows = stats;
  errors.push(...failures);
}
writeFileSync(join(dir, "report.json"), JSON.stringify(report, null, 2) + "\n");
console.log("iron_engine", rows.length, "tabs,", errors.length, "errors,", dir);
if (errors.length) {
  console.error(errors.join("\n"));
  process.exitCode = 1;
}
