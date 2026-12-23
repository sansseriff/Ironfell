// Editing in 3D views: selecting, the handles, turning a frame's view for
// good, and 2D pages standing in 3D ones, drawn and edited there.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
const seen = [];
const near = (a, b, by, what) => assert(Math.abs(a - b) <= by, `${what}: ${a}, expected ${b}`);
try {
  const dpr = +(process.env.DPR || 1);
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: dpr, colorScheme: "light" });
  const errors = seen;
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => /panicked|validation|commandFailed/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  await page.waitForTimeout(400);
  const settle = (ms = 150) => page.waitForTimeout(ms);
  const edit = async (xml) => {
    const r = await page.evaluate((x) => window.__iron.edit(x), `<edit>${xml}</edit>`);
    assert(r.ok, JSON.stringify(r).slice(0, 600));
    await settle(300);
  };
  const view = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const id = async (ty, name) => {
    const found = (await view()).match(new RegExp(`<${ty} id="([^"]+)" name="${name}"`));
    return assert(found, `no ${ty} ${name}`), found[1];
  };
  /** One of a node's attributes, as numbers. */
  const read = async (node, key, or) => {
    const tag = (await view()).match(new RegExp(`<\\w+ id="${node}"[^>]*>`))[0];
    if (!["", "r", "s"].includes(key)) {
      const at = tag.match(new RegExp(` ${key}="([^"]*)"`));
      return at ? [Number(at[1])] : or;
    }
    return ["x", "y", "z"].map((axis, i) => Number(tag.match(new RegExp(` ${key}${axis}="([^"]*)"`))?.[1] ?? or?.[i] ?? (key === "s" ? 1 : 0)));
  };
  const selection = () => page.evaluate(() => window.__iron.selection());
  const box = (panel) => page.evaluate((panel) => {
    const b = document.querySelector(`[data-canvas-panel="${panel}"], [data-panel-id="${panel}"]`).getBoundingClientRect();
    return { x: b.x, y: b.y, w: b.width, h: b.height };
  }, panel);
  const drag = async (from, to, { keys = [], steps = 6, release = true } = {}) => {
    await page.mouse.move(...from);
    for (const k of keys) await page.keyboard.down(k);
    await settle(80);
    await page.mouse.down();
    await page.mouse.move(...to, { steps });
    await settle(80);
    if (release) await page.mouse.up();
    for (const k of keys) await page.keyboard.up(k);
    await settle();
  };
  // Long enough after that the next press is not its double.
  const click = async (at) => (await page.mouse.move(...at), await settle(60), await page.mouse.down(), await page.mouse.up(), await settle(420));
  const twice = async (at) => (await page.mouse.move(...at), await settle(60), await page.mouse.dblclick(...at), await settle(450));
  const undo = async () => (await page.keyboard.press("ControlOrMeta+z"), await settle(500));
  const shot = (name) => process.env.OUT && page.screenshot({ path: `${process.env.OUT}/3d-${name}-${dpr}.png` });
  /** The middle, in CSS px, and count of pixels a test passes in a clip. */
  const find = async (clip, test, png) => {
    const src = (png ?? (await page.screenshot({ clip: { x: clip.x, y: clip.y, width: clip.w, height: clip.h } }))).toString("base64");
    return page.evaluate(async ([src, test, dpr, clip]) => {
      const img = await createImageBitmap(await (await fetch("data:image/png;base64," + src)).blob());
      const g = new OffscreenCanvas(img.width, img.height).getContext("2d");
      g.drawImage(img, 0, 0);
      const { data: p } = g.getImageData(0, 0, img.width, img.height);
      const is = new Function("r", "g", "b", "return " + test);
      let [n, x, y] = [0, 0, 0];
      for (let i = 0; i < p.length; i += 4)
        if (is(p[i], p[i + 1], p[i + 2])) n++, (x += (i / 4) % img.width), (y += Math.floor(i / 4 / img.width));
      return { n: n / dpr / dpr, at: [clip.x + x / n / dpr, clip.y + y / n / dpr] };
    }, [src, test, dpr, clip]);
  };
  const RED = "r>200&&g<60&&b<60", GREEN = "r<80&&g>150&&b<90";

  await edit(`<composition id="$c" name="room" dims="3d"><mesh name="cube" asset="cube"/></composition>`);
  const [room, cube] = [await id("composition", "room"), await id("mesh", "cube")];
  const main = (await view()).match(/<composition id="([^"]+)"/)[1];
  await page.evaluate((id) => window.__dock.addPanel({
    id: "room", component: "view", title: "room", params: { spec: { source: id, notation: "composition" } }, position: { referencePanel: "viewer", direction: "right" },
  }), room);
  await settle(700);
  const area = await box("room");
  const mid = [area.x + area.w / 2, area.y + area.h / 2];
  await shot("start");

  await click(mid);
  assert.deepEqual(await selection(), [cube]);
  await shot("handles");
  // The page is framed round the cube, seen from above: up is up.
  const up = 112 * Math.cos(0.5743);
  await drag([mid[0], mid[1] - up], [mid[0], mid[1] - up - 60]);
  let pos = await read(cube, "");
  assert(pos[0] === 0 && pos[2] === 0 && pos[1] > 0.1, "the Y arrow moves along y: " + pos);
  await undo();
  assert.deepEqual(await read(cube, "", [0, 0, 0]), [0, 0, 0]);
  await drag([mid[0], mid[1] - up], [mid[0], mid[1] - up - 60], { release: false });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await settle();
  assert.deepEqual(await read(cube, "", [0, 0, 0]), [0, 0, 0], "Esc gives a move up");
  console.log("ok select, move by an arrow, undo, Esc");

  // The outer ring turns about the line of sight, a quarter here.
  const r = 90 / Math.SQRT2;
  await drag([mid[0] + r, mid[1] - r], [mid[0] - r, mid[1] - r], { steps: 12, keys: ["Shift"] });
  const turned = await read(cube, "r");
  assert(turned.some((n) => Math.abs(n) > 0.5), "turned: " + turned);
  assert.deepEqual(await read(cube, "", [0, 0, 0]), [0, 0, 0]);
  await undo();
  // The red block, along the cube's own x.
  await drag([mid[0] + 52, mid[1]], [mid[0] + 104, mid[1]]);
  const grown = await read(cube, "s");
  near(grown[0], 2, 0.1, "grown along x");
  assert(grown[1] === 1 && grown[2] === 1);
  await undo();
  // By its body: under the pointer, across the view.
  await drag([mid[0] - 120, mid[1] - 40], [mid[0] - 60, mid[1] - 40]);
  pos = await read(cube, "");
  assert(pos[0] > 0.1 && Math.abs(pos[1]) < 1e-9 && Math.abs(pos[2]) < 1e-9, "carried: " + pos);
  await undo();
  await drag([mid[0] - 120, mid[1] - 40], [mid[0] - 119, mid[1] - 40]);
  assert.deepEqual(await read(cube, "", [0, 0, 0]), [0, 0, 0], "a click moves nothing");
  console.log("ok turn, scale, carry");

  // Beside everything: a drag turns the view, a click lets go.
  const corner = [area.x + 30, area.y + area.h - 40];
  const undone = await page.evaluate(() => window.__iron.save());
  await drag(corner, [corner[0] + 80, corner[1] - 30]);
  assert.deepEqual(await selection(), [cube], "turning keeps the selection");
  assert.equal(await page.evaluate(() => window.__iron.save()), undone, "a panel's view is not the document's");
  await click(corner);
  assert.deepEqual(await selection(), []);
  await drag([corner[0] + 80, corner[1] - 30], corner);
  console.log("ok turn a panel's view");

  // The same page in a frame on a 2D page.
  await edit(`<embed in="${main}" name="window" x="60" y="60" w="360" h="360" source="${room}"/>`);
  const frame = await id("embed", "window");
  const flat = await box("viewer");
  const here = (x, y) => [flat.x + x, flat.y + y];
  await settle(300);
  await click(here(240, 240));
  assert.deepEqual(await selection(), [frame]);
  await drag(here(240, 240), here(270, 240));
  assert.deepEqual([await read(frame, "x"), await read(frame, "y")], [[90], [60]], "a frame moves like anything else");
  await undo();
  await twice(here(80, 400));
  await drag(here(80, 400), here(180, 380));
  let yaw = await read(frame, "yaw", null);
  assert(yaw, "no turn in " + (await view()).match(/<embed [^>]*name="window"[^>]*>/)[0]);
  near(yaw[0], -1, 0.05, "turned for good");
  await page.mouse.wheel(0, -200);
  await settle(700);
  assert((await read(frame, "zoom"))[0] > 1.2, "the wheel brings it closer");
  await undo();
  await undo();
  assert(Math.abs((await read(frame, "yaw", [0]))[0]) < 1e-9, "undo turns it back");
  await click(here(240, 240));
  assert.deepEqual(await selection(), [cube], "inside the frame");
  await shot("frame");
  await page.keyboard.press("Escape");
  await settle();
  assert.deepEqual(await selection(), [frame], "Esc leaves the frame");
  await click(here(240, 240));
  assert.deepEqual(await selection(), [frame]);
  await page.keyboard.press("Escape");
  await click(here(240, 500));
  console.log("ok a frame moves, is gone into, turned, zoomed and left");

  // A 2D page standing in the room.
  await edit(`<composition id="$k" name="card" dims="2d"><rect name="paper" x="0" y="0" w="300" h="200" color="#ffffff"/><rect name="dot" x="40" y="40" w="60" h="60" color="#ff0000"/><rect name="leaf" x="200" y="100" w="60" h="60" color="#00cc00"/></composition>`);
  const [card, dot, leaf] = [await id("composition", "card"), await id("rect", "dot"), await id("rect", "leaf")];
  await edit(`<embed in="${room}" name="board" source="${card}" x="-1.5" y="1" z="1.2"/>`);
  const board = await id("embed", "board");
  await settle(500);
  await shot("plane");
  const clip = { ...area, y: area.y + 50, h: area.h - 130 };
  let red = await find(clip, RED), green = await find(clip, GREEN);
  assert(red.n > 300 && green.n > 300, JSON.stringify([red, green]));
  assert(red.at[0] < green.at[0] && red.at[1] < green.at[1], "upright, not mirrored");
  const inFrame = await find({ x: flat.x + 60, y: flat.y + 60, w: 360, h: 360 }, RED);
  assert(inFrame.n > 50, "in the frame on the 2D page: " + JSON.stringify(inFrame));
  for (const source of [room, main]) {
    const data = await page.evaluate(async (source) => {
      const start = await window.__iron.command({ op: "picture", source });
      for (let i = 0; i < 100; i++) {
        const r = await window.__iron.command({ op: "picture_poll", ticket: start.ticket, cancel: false });
        if (r.image) return r.image.data;
        if (r.error || start.error) throw new Error(JSON.stringify([start, r]));
        await new Promise((done) => setTimeout(done, 30));
      }
    }, source);
    const got = await find(clip, RED, Buffer.from(data, "base64"));
    assert(got.n > 100, `an agent's picture of ${source}: ${JSON.stringify(got)}`);
  }
  await edit(`<set id="${dot}" color="#0000ff"/>`);
  assert((await find(clip, RED)).n < 5 && (await find(clip, "r<60&&g<60&&b>200")).n > 300, "an edit of the page shows on the plane");
  await undo();
  console.log("ok a 2D page stands in the room, in a frame and for agents");

  // Whole until gone into.
  await click(red.at);
  assert.deepEqual(await selection(), [board]);
  await page.keyboard.press("Escape");
  await click(corner);
  await click(red.at);
  await twice(red.at);
  assert.deepEqual(await selection(), [dot], "gone into, onto what was pressed");
  await shot("inside");
  const toward = red.at.map((n, i) => n + (green.at[i] - n) / 2);
  await drag(red.at, toward);
  const at = [(await read(dot, "x"))[0], (await read(dot, "y"))[0]];
  near(at[0], 120, 12, "dragged halfway to the leaf, x");
  near(at[1], 70, 12, "dragged halfway to the leaf, y");
  const now = await find(clip, RED);
  near(now.at[0], toward[0], 3, "it is under the pointer");
  near(now.at[1], toward[1], 3, "it is under the pointer");
  await undo();
  await click(green.at);
  assert.deepEqual(await selection(), [leaf], "still inside");
  await page.keyboard.press("Escape");
  await settle();
  assert.deepEqual(await selection(), [board], "Esc leaves the plane");
  // Straight through, with the key that selects deeply.
  await click(corner);
  await drag(red.at, toward, { keys: ["Meta"] });
  assert.deepEqual(await selection(), [dot]);
  near((await read(dot, "x"))[0], 120, 12, "dragged straight through");
  await undo();
  // The handles of the plane as a whole.
  await click(corner);
  await click(green.at);
  assert.deepEqual(await selection(), [board]);
  await drag(green.at, [green.at[0] + 40, green.at[1]]);
  const moved = await read(board, "");
  assert(moved[0] > -1.45 && Math.abs(moved[1] - 1) < 1e-6, "the plane is carried: " + moved);
  await undo();
  console.log("ok a plane is gone into, edited, left and carried");

  await edit(`<delete id="${board}"/>`);
  assert((await find(clip, RED)).n < 5, "a deleted plane is gone");
  await undo();
  assert((await find(clip, RED)).n > 300, "and back");
  await page.evaluate(async () => window.__iron.load(await window.__iron.save()));
  await settle(900);
  red = await find(clip, RED);
  assert(red.n > 300, "reloaded");
  assert.deepEqual(errors, []);
  console.log("PASS editing in 3D");
} catch (e) {
  if (seen.length) console.log(seen.join("\n").slice(0, 3000));
  if (process.env.OUT) await browser.contexts()[0]?.pages()[0]?.screenshot({ path: process.env.OUT + "/3d-fail.png" });
  throw e;
} finally {
  await browser.close();
}
