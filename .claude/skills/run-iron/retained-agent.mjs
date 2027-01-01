// Agent pictures, narrative edits, Layers and cross-panel links through the
// normal iron_engine worker, in a disposable document. BASE and DPR as usual.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { createNarrative } from "./narrative.mjs";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
const limit = setTimeout(() => { console.error("timed out"); process.exit(1); }, 60000);
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: Number(process.env.DPR || 1) });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (/panicked at|GPUValidationError/.test(m.text())) errors.push(m.text()); });
  if (process.env.SHOW_FAILED) page.on("requestfailed", (r) => console.log("failed", r.url()));
  await page.goto((process.env.BASE || "http://localhost:5379/Ironfell/") + "?demo=scene");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  const wait = (ms = 200) => page.waitForTimeout(ms);
  await wait(1000);
  const cmd = (c) => page.evaluate((c) => window.__iron.command(c), c);
  const run = async (body) => {
    const r = await page.evaluate((b) => window.__iron.code.run(b), body);
    assert.ok(r.ok, JSON.stringify(r.error ?? r));
    return r;
  };
  // Decoded in the page: RGB at composition points, by the frame's own mapping.
  const colours = (image, frame, points) => page.evaluate(async ({ image, frame, points }) => {
    const img = new Image();
    img.src = `data:${image.mediaType};base64,${image.data}`;
    await img.decode();
    const c = document.createElement("canvas");
    [c.width, c.height] = [img.width, img.height];
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    return { size: [img.width, img.height], at: points.map(([x, y]) => [...g.getImageData(Math.floor((x - frame.origin[0]) * frame.density), Math.floor((y - frame.origin[1]) * frame.density), 1, 1).data].slice(0, 3)) };
  }, { image, frame, points });
  const shot = (source, options = {}) => page.evaluate(async ({ source, options }) => {
    const { op, ...o } = { region: null, density: null, panel: null, ...options };
    const start = await window.__iron.command({ op: "picture", source, ...o });
    if (!start.ok) return start;
    for (let i = 0; i < 200; i++) {
      const r = await window.__iron.command({ op: "picture_poll", ticket: start.ticket, cancel: false });
      if (!r.pending) return r;
      await new Promise((r) => setTimeout(r, 25));
    }
    return { ok: false, error: "never finished" };
  }, { source, options });

  // A page no panel shows, drawn by nobody but the capture.
  const { returned: hidden } = await run(`
    const tx = await iron.tx(), page = tx.createComposition('Hidden card', '2d');
    tx.createNode(page, 'rect', { x:-40, y:20, width:100, height:60, fill:'#ff0000' });
    tx.createNode(page, 'rect', { x:10, y:20, width:50, height:60, fill:'#0000ff' });
    await tx.commit('card');
    return page.id;`);
  const whole = await shot(hidden);
  assert.ok(whole.ok, whole.error);
  assert.deepEqual(whole.frame.content, [-40, 20, 60, 80]);
  let c = await colours(whole.image, whole.frame, [[-39, 21], [9, 79], [11, 21], [59, 79], [-45, 50], [30, 85]]);
  assert.deepEqual(c.size, whole.frame.size);
  assert.deepEqual(c.at, [[255, 0, 0], [255, 0, 0], [0, 0, 255], [0, 0, 255], [255, 255, 255], [255, 255, 255]]);
  const crop = await shot(hidden, { region: [0, 30, 20, 40], density: 3 });
  assert.deepEqual(crop.frame.size, [60, 30]);
  c = await colours(crop.image, crop.frame, [[9.5, 35], [10.5, 35]]);
  assert.deepEqual(c.at, [[255, 0, 0], [0, 0, 255]]);
  const blank = await shot(hidden, { region: [500, 500, 520, 520] });
  assert.equal(blank.pixels.transparent, 1);
  assert.equal(blank.pixels.uniform, true);
  assert.match((await shot("nowhere")).error, /no composition/);
  assert.match((await shot(hidden, { region: [0, 0, 9000, 10], density: 1 })).error, /1568/);
  const world = (await cmd({ op: "compositions" })).find((c) => c.dims === "3d");
  const solid = await shot(world.id);
  assert.deepEqual(solid.frame.size, [800, 600]);
  assert.ok(solid.pixels.differs > 0.02, JSON.stringify(solid.pixels));
  // What the agent calls, then the same page in the theme the app is not in.
  const sdk = await run(`const a = await iron.capture('${hidden}'); const b = await iron.capture('${hidden}', { theme:'dark' }); return [a.pixels.corner, b.pixels.corner];`);
  assert.deepEqual(sdk.returned, [[255, 255, 255], [18, 19, 20]]);
  assert.equal(sdk.images?.length ?? 2, 2);
  const draft = await run(`const tx = await iron.tx(); tx.createNode('${hidden}', 'rect', { x:200, y:20, width:20, height:20, fill:'#00ff00' });
    const p = await tx.preview({ shots:[{ source:'${hidden}' }] }); return p.shots ? p.shots[0].frame.content : p;`);
  assert.deepEqual(draft.returned, [-40, 20, 220, 80]);
  assert.deepEqual((await shot(hidden)).frame.content, [-40, 20, 60, 80], "a preview never edits the document");
  console.log("iron_engine agent pictures, crops, 3D, dark theme and preview passed");

  // Narrative: create, read, edit, live value, export, undo.
  const made = await cmd({ op: "narrative_create", name: "Notes", markdown: "# Title\n\nFirst paragraph.", actor: "human" });
  assert.ok(made.ok, made.error);
  let n = await cmd({ op: "narrative_read", source: made.id });
  assert.deepEqual(n.blocks.map((b) => b.text), ["Title", "First paragraph."]);
  const text = await page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const square = text.match(/<rect id="([^"]+)" name="square"/)?.[1] ?? text.match(/<rect[^>]*name="square"[^>]*>/)[0].match(/id="([^"]+)"/)[1];
  const more = await createNarrative(page, "Live", `The :e[square]{${square}} is at :val{${square}.transform2d.x}.`);
  const live = await cmd({ op: "narrative_value", expression: `fmt(${square}.transform2d.x)` });
  assert.equal(live.text, "500");
  assert.match((await cmd({ op: "narrative_markdown", source: more.id, ids: false })).markdown, /:e\[square\]/);
  assert.ok((await cmd({ op: "narrative_targets", query: "squ" })).targets.some((t) => t.id === square));
  await cmd({ op: "agent_undo", instance: (await cmd({ op: "version" })).instance });
  assert.equal((await cmd({ op: "narrative_read", source: more.id })).ok, false);

  // Pointing at a node from a panel lights it, with no document redraw.
  const r = await page.locator('[data-panel-id="viewer"]').boundingBox();
  await page.mouse.move(r.x + 20, r.y + r.height - 20);
  await wait();
  const clip = { x: r.x + 480, y: r.y + 400, width: 120, height: 120 };
  const work = async () => (await cmd({ op: "frame_stats" })).work;
  const rest = (await page.screenshot({ clip })).toString("base64");
  const before = await work();
  await cmd({ op: "narrative_probe", node: square, action: "hover" });
  await wait();
  assert.notEqual((await page.screenshot({ clip })).toString("base64"), rest);
  await cmd({ op: "narrative_probe", node: "", action: "unhover" });
  await wait();
  assert.equal((await page.screenshot({ clip })).toString("base64"), rest);
  assert.equal((await work()).placements, before.placements);
  await cmd({ op: "focus", node: square });
  // The view glides there in half a second.
  await page.waitForTimeout(700);
  const cam = await cmd({ op: "view_camera", panel: "viewer" });
  assert.ok(Math.abs(cam.x - 540) < 6 && Math.abs(cam.y - 460) < 6, JSON.stringify(cam));

  // Layers and the inspector author through the same transactions.
  const named = await cmd({ op: "author", verb: "rename", args: JSON.stringify({ node: square, name: "tile" }) });
  assert.ok(named.ok, named.error);
  assert.match(await page.evaluate(() => window.__iron.view({ fidelity: "full" })), /name="tile"/);
  await cmd({ op: "agent_undo", instance: (await cmd({ op: "version" })).instance });
  assert.match(await page.evaluate(() => window.__iron.view({ fidelity: "full" })), /name="square"/);
  const svg = await cmd({ op: "export_svg", scope: hidden });
  assert.match(svg.svg, /#ff0000|#f00|rgb\(255/i);
  assert.ok((await cmd({ op: "fonts" })).families.length > 5);
  assert.match((await cmd({ op: "view_context", panel: "viewer" })).text, /./);
  // No SDK commit or panel has requested these models. Metadata observes
  // status without waking them. Output reads wait for just their target.
  const fresh = await page.evaluate(() => __iron.edit(
    "<edit>" + ["read", "export", "capture", "asleep"].map(key =>
      `<composition id="$${key}" name="fresh ${key}"><code_model id="$m${key}" name="${key}" model="code:js" source="defineModel(() => ({ outputs: { answer: 42 } }))" input="1" debounce="0"/>
       <rect x="0" y="0" w="{= get(get($m${key}, 'data', record()), 'answer', 1)}" h="15"/></composition>`
    ).join("") + "</edit>"
  ));
  assert.ok(fresh.ok, JSON.stringify(fresh));
  const ids = fresh.aliases;
  const status = async () => (await cmd({ op: "model_status", nodes: [ids.$mread, ids.$mexport, ids.$mcapture, ids.$masleep] })).models.map(m => m.status);
  await run("return await iron.index()");
  assert.deepEqual(await status(), ["idle", "idle", "idle", "idle"]);
  assert.equal((await run(`return (await iron.get("${ids.$mread}")).data.answer`)).returned, 42);
  assert.match(await page.evaluate(id => __iron.exportSvg(id), ids.$export), /42/);
  const picture = await run(`return (await iron.capture("${ids.$capture}")).frame.content`);
  assert.deepEqual(picture.returned, [0, 0, 42, 15]);
  await run(`return await iron.query({in: "${ids.$read}", name: "read"})`);
  assert.deepEqual(await status(), ["ready", "ready", "ready", "idle"]);
  assert.deepEqual(errors, []);
  console.log("iron_engine narrative, Layers, links, focus and SVG export passed");
} finally {
  clearTimeout(limit);
  await browser.close();
}
