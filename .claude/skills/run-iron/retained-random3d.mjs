// TD-2. Replay a sequence by passing its seed and optional edit count.
import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { chromium } from "playwright-core";
import { settled } from "./settled.mjs";

const seed = Number(process.argv[2] ?? 1);
const steps = Number(process.argv[3] ?? 60);
const dpr = Number(process.env.DPR ?? 1);
assert.ok(Number.isSafeInteger(seed) && Number.isSafeInteger(steps) && steps > 0);
let state = seed >>> 0;
function pick(items) {
  state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
  return items[Math.floor(state / 2 ** 32 * items.length)];
}
const value = () => pick(["-.8", "-.45", ".2", ".55", ".9"]);
const position = () => `x="${value()}" y="${value()}" z="${value()}"`;
const rotation = () => `rx="${value()}" ry="${value()}" rz="${value()}"`;
const scale = () => `sx="${value()}" sy="${value()}" sz=".6"`;
const look = () => pick(['color="#cc3311"', 'color="#22aa5560"', 'look="glass"',
  'look="matte"', 'look="unlit"', 'fill.opacity=".6"']);
const asset = () => pick(["cube", "sphere", "torus", "cylinder"]);
const cap = ",cap:record(positions:series(-.4,-.4,.1,.4,-.4,.1,0,.4,.1),indices:series(0,1,2))";

// The two corner markers keep the automatic camera fixed across edits.
const setup = `
<composition id="$room" name="room" dims="3d" ground="shadow">
  <mesh id="$lo" asset="cube" x="-4" y="-3" z="-4" sx=".05" sy=".05" sz=".05"/>
  <mesh id="$hi" asset="cube" x="4" y="3" z="4" sx=".05" sy=".05" sz=".05"/>
  <mesh asset="cube" color="#2244aa" sx="-.4" sy=".6" sz=".5"/>
</composition>
<model name="model"/>
<library name="parts"><definition id="$joint" name="joint">
  <port_spec id="$k" name="k" kind="value" dir="in" signal="0.3" datatype="number"/>
  <template dims="3d">
    <group y=".2"><mesh id="$pin" asset="cylinder" x="{= $k}" sx=".3" sy=".5" sz=".3" color="#3377cc"/></group>
    <mesh id="$base" asset="cube" z=".4" sx=".3" sy=".3" sz=".3" color="#cc7733"/>
    <light kind="point" intensity=".12" y="1" color="#ccffcc"/>
    <group slot.name="tip" z=".6"/>
  </template>
</definition></library>`;

function nextEdit({nodes}, {$room, $lo, $hi, $joint, $base, $pin}, undo, redo) {
  // Choose only live authored nodes below this room. After undo or deletion
  // the saved tree still contains tombstones. Never move a group into itself.
  function ancestors(id) {
    const path = [];
    for (let p = nodes[id].parent; p; p = nodes[p].parent) {
      if (p === $room) return path;
      if (nodes[p].tombstoned != null || nodes[p].ty !== "group") return;
      path.push(p);
    }
  }
  const live = Object.keys(nodes).filter(id => id !== $lo && id !== $hi &&
    nodes[id].tombstoned == null && ["mesh","group","use","light"].includes(nodes[id].ty) && ancestors(id));
  const mesh = pick(live.filter(id => nodes[id].ty === "mesh"));
  const use = pick(live.filter(id => nodes[id].ty === "use"));
  const light = pick(live.filter(id => nodes[id].ty === "light"));
  const id = pick(live);
  const groups = live.filter(g => nodes[g].ty === "group" && g !== id &&
    ancestors(g).length < 2 && !ancestors(g).includes(id));
  const parent = pick([$room, ...groups]);
  const choices = ["mesh","mesh","copies","group","use","use"];
  choices.push("light","ground");
  if (light) choices.push("power","switch","aim");
  if (id) choices.push("pose","pose","pose","delete","reparent","reorder");
  if (mesh) choices.push("look","asset","section","cap");
  if (use) choices.push("part","slot");
  if (undo) choices.push("undo","undo");
  if (redo) choices.push("redo","redo","redo");
  const kind = pick(choices);
  function xml() {
    switch (kind) {
      case "light": return `<light in="${parent}" kind="${pick(["sun","spot"])}" shadow="true" y="2" z="2" rx="-.8"/>`;
      case "aim": return `<set id="${light}" ${rotation()}/>`;
      case "ground": return `<set id="${$room}" ground="${pick(["none","shadow"])}"/>`;
      case "power": return `<set id="${light}" intensity="${pick([0,.7,1])}" color="#ff7733"/>`;
      case "switch": return `<set id="${light}" visible="${pick([true,false])}" shadow="${pick([true,false])}"/>`;
      case "mesh": return `<mesh in="${parent}" asset="${asset()}" ${position()} ${scale()} ${look()}/>`;
      case "copies": return [-.4,0,.4].map(x =>
        `<mesh in="${parent}" asset="cube" x="${x}" y=".3" sx=".2" sy=".2" sz=".2"/>`).join("");
      case "group": return `<group in="${parent}" ${position()} ${rotation()}/>`;
      case "use": return `<place def="${$joint}" in="${parent}" position="${value()},${value()},0" k="${value()}"/>`;
      case "pose": return `<set id="${id}" ${pick([position,rotation,scale])()}/>`;
      case "delete": return `<delete id="${id}"/>`;
      case "reparent": return `<reparent id="${id}" in="${parent}"/>`;
      case "reorder": return `<reparent id="${id}" in="${nodes[id].parent}" first="true"/>`;
      case "look": return `<set id="${mesh}" ${look()}/>`;
      case "asset": return `<set id="${mesh}" asset="${asset()}"/>`;
      case "section":
      case "cap": return `<set id="${mesh}" asset="cube" geometry="{= record(clip:record(plane:series(1,0,0,${value()})${kind === "cap" ? cap : ""}))}"/>`;
      case "part": return `<set id="${use}/${pick([$pin,$base]).slice(1)}" ${pick([look(), 'sx="-.4"', 'y=".5"'])}/>`;
      case "slot": return `<mesh in="${use}" slot.name="tip" asset="sphere" sx=".3" sy=".3" sz=".3" ${look()}/>`;
    }
  }
  return [kind, xml()];
}

const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  console.log("iron_engine WebGPU Chrome", browser.version(), dpr+"x", "seed", seed);
  const errors = [];
  async function tab() {
    const p = await browser.newPage({viewport:{width:1300,height:800},colorScheme:"light",deviceScaleFactor:dpr});
    p.on("pageerror", e => errors.push(String(e)));
    p.on("console", m => /panicked|validation|uncaptured error/i.test(m.text()) && errors.push(m.text()));
    await p.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
    await p.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
    return p;
  }
  const page = await tab(), ref = await tab();
  async function edit(xml) {
    const r = await page.evaluate(x => __iron.edit(x), `<edit>${xml}</edit>`);
    assert.ok(r.ok, JSON.stringify(r).slice(0,800));
    return r.aliases;
  }
  const ids = await edit(setup);
  async function open(p) {
    await p.evaluate(room => {
      __dock.addPanel({id:"a", component:"view", title:"a",
        params:{spec:{source:room,notation:"composition"}},
        position:{referencePanel:"viewer",direction:"within"}}).api.setActive();
    }, ids.$room);
    await p.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds === 1);
  }
  async function shot(p) {
    // As in retained-parts3d, let the compositor present the refined
    // image after input before taking the comparison shot.
    await p.waitForTimeout(240);
    await p.screenshot();
    await p.waitForTimeout(220);
    await settled(p);
    const b = await p.locator('[data-panel-id="a"]').boundingBox();
    return p.screenshot({clip:{x:b.x+6,y:b.y+40,width:b.width-12,height:b.height-140}});
  }
  await open(page);
  const save = () => page.evaluate(() => __iron.save());
  let doc = await save(), undo = 0, redo = 0;
  const counts = {};
  for (let i=1; i<=steps; i++) {
    const [kind, xml] = nextEdit(JSON.parse(doc), ids, undo, redo);
    console.log(i, xml ?? kind);
    if (xml) {
      await edit(xml);
    } else {
      await page.keyboard.press(kind === "undo" ? "ControlOrMeta+z" : "ControlOrMeta+Shift+z");
      await page.waitForFunction(async prev => await __iron.save() !== prev, doc, {timeout:5000});
    }
    const next = await save();
    if (doc !== next) {
      undo += kind === "undo" ? -1 : 1;
      redo = xml ? 0 : redo + (kind === "undo" ? 1 : -1);
    }
    doc = next;
    counts[kind] = (counts[kind] ?? 0) + 1;
    await ref.evaluate(s => __iron.load(s), doc);
    await open(ref);
    const live = await shot(page), fresh = await shot(ref);
    if (!live.equals(fresh) && process.env.OUT) {
      await writeFile(`${process.env.OUT}/${seed}-${i}-live.png`, live);
      await writeFile(`${process.env.OUT}/${seed}-${i}-fresh.png`, fresh);
    }
    assert.ok(live.equals(fresh), `seed ${seed}, edit ${i} differs from a fresh scene`);
    assert.deepEqual(errors, []);
    await ref.evaluate(() => { __dock.getPanel("a").api.close() });
    await ref.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds === 0);
  }
  const work = await page.evaluate(async () => (await __iron.command({op:"frame_stats"})).work);
  assert.equal(work.rebuilds, 1);
  console.log(counts);
  console.log("PASS random3d", seed, steps, "comparisons, one rebuild");
} finally {
  await browser.close();
}
