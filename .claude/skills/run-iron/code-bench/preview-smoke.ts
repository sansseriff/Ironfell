#!/usr/bin/env bun
import assert from "node:assert/strict";
import { PageHost } from "./page-host";
import { decodePng } from "./png";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED|Engine message failed theme.*engine is not attached/s;
const W = 320, H = 240;

type ModelImage = { name: string; mediaType: string; data: string };
type PreviewResult = { ok: boolean; version: number; image?: string; errors?: string[]; layout?: unknown };
type Snap = { version: number; save: string | null; canUndo: boolean | null; canRedo: boolean | null };

function attachedImage(marker: string | undefined, images: ModelImage[] | undefined): ModelImage {
  assert.ok(Array.isArray(images) && images.length === 1, `expected 1 attached image, got ${images?.length ?? "none"}`);
  assert.equal(marker, `[${images[0].name}: image 1, attached]`, `unexpected preview image marker: ${JSON.stringify(marker)}`);
  return images[0];
}

function decodeAndCount(image: ModelImage | undefined) {
  assert.ok(image && image.mediaType === "image/png", `expected image/png, got ${image?.mediaType}`);
  const { w, h, bpp, data } = decodePng(Buffer.from(image.data, "base64"));
  let red = 0, green = 0, blue = 0;
  for (let i = 0; i < data.length; i += bpp) {
    const r = data[i], g = data[i + 1], b = data[i + 2];
    if (r > 170 && g < 80 && b < 80) red++;
    else if (g > 170 && r < 80 && b < 80) green++;
    else if (b > 170 && r < 80 && g < 90) blue++;
  }
  return { w, h, red, green, blue };
}

function assertUnchanged(before: Snap, after: Snap, label: string) {
  assert.ok(typeof before.save === "string" && before.save.length > 0, `${label}: live save unavailable`);
  assert.equal(after.version, before.version, `${label}: version changed`);
  assert.equal(after.save, before.save, `${label}: live save changed`);
  assert.deepEqual([after.canUndo, after.canRedo], [before.canUndo, before.canRedo], `${label}: undo/redo changed`);
}

const SNAP_JS = `const waitFrames=(n=4)=>new Promise(r=>{const f=()=>(--n<=0?r(true):requestAnimationFrame(f));requestAnimationFrame(f)});
const snap=async(wantVer)=>{await waitFrames(4);const g=(()=>{}).constructor("return this")().__iron;
if(wantVer!==undefined&&typeof g?.protocolState==="function")for(let i=0;i<20&&g.protocolState().version<wantVer;i++)await waitFrames(1);
const p=typeof g?.protocolState==="function"?g.protocolState():null;
return{version:(await iron.index()).version,save:typeof g?.save==="function"?await g.save():null,canUndo:p?p.canUndo:null,canRedo:p?p.canRedo:null}};`;

const runSdk = async (host: PageHost, script: string): Promise<{ returned: any; images?: ModelImage[] }> => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(SNAP_JS + "\n" + script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return { returned: res.returned, images: res.images };
};

const host = await PageHost.launch({ size: "1200x800@1" });
try {
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  const unexpectedBoot = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
  assert.equal(unexpectedBoot.length, 0, `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);

  // 1. Preview proposed 2D composition (Ref): real PNG red pixels, live isolation, unmodified pending refs, then commit.
  const { returned: s1, images: img1 } = await runSdk(host, `
    const before = await snap(), tx = await iron.tx();
    const comp = tx.createComposition("Preview2D", "2d");
    const rect = tx.createNode(comp, "rect", { name: "RedCard", x: 20, y: 20, width: 220, height: 140, fill: "#e02020" });
    const preview = await tx.preview({ composition: comp, width: ${W}, height: ${H} });
    const afterPreview = await snap();
    const refsAfter = { compId: comp.id ?? null, rectId: rect.id ?? null, compStr: String(comp), rectStr: String(rect) };
    const committed = preview.ok ? await tx.commit("commit previewed 2d", preview.version) : null;
    const afterCommit = committed?.ok ? await snap(committed.version) : null;
    const committedRect = committed?.ok && rect.id ? await iron.get(rect.id) : null;
    return { before, aliases: [comp.alias, rect.alias], preview, afterPreview, refsAfter, committed, afterCommit, refsCommitted: [comp.id ?? null, rect.id ?? null], committedRect };
  `);
  const p1: PreviewResult = s1.preview;
  assert.ok(p1.ok && p1.version === s1.before.version, `preview1 failed: ${JSON.stringify(p1)}`);
  const c1 = decodeAndCount(attachedImage(p1.image, img1));
  assert.ok(c1.red > 500 && c1.blue < 50 && c1.green < 50, `expected red 2D preview pixels: ${JSON.stringify(c1)}`);
  assertUnchanged(s1.before, s1.afterPreview, "preview1");
  assert.deepEqual(s1.refsAfter, { compId: null, rectId: null, compStr: s1.aliases[0], rectStr: s1.aliases[1] });
  assert.ok(s1.committed?.ok && s1.committed.version > s1.before.version, `commit after preview failed: ${JSON.stringify(s1.committed)}`);
  assert.ok(s1.refsCommitted[0]?.startsWith("#") && s1.refsCommitted[1]?.startsWith("#"));
  assert.ok(s1.afterCommit.version === s1.committed.version && s1.afterCommit.save !== s1.before.save);

  // 2. Preview edit on existing composition (string id), intervening commit, then stale version rejection.
  const [compId, rectId]: [string, string] = s1.refsCommitted;
  const { returned: s2, images: img2 } = await runSdk(host, `
    const base = await snap(), tx = await iron.tx();
    tx.set(${JSON.stringify(rectId)}, { fill: "#2040e0" });
    const preview = await tx.preview({ composition: ${JSON.stringify(compId)}, width: ${W}, height: ${H} });
    const afterPreview = await snap(), other = await iron.tx();
    other.createParam(${JSON.stringify(compId)}, "intervening", 1);
    const inter = preview.ok ? await other.commit("intervening edit", base.version) : null;
    const afterInter = inter?.ok ? await snap(inter.version) : null;
    const stale = inter?.ok ? await tx.commit("stale after preview", preview.version) : null;
    return { base, preview, afterPreview, inter, afterInter, stale, afterStale: inter?.ok ? await snap() : null, afterStaleRect: inter?.ok ? await iron.get(${JSON.stringify(rectId)}) : null };
  `);
  const p2: PreviewResult = s2.preview;
  assert.ok(p2.ok && p2.version === s2.base.version, `preview2 failed: ${JSON.stringify(p2)}`);
  const c2 = decodeAndCount(attachedImage(p2.image, img2));
  assert.ok(c2.blue > 500 && c2.red < 50 && c2.green < 50, `expected blue 2D preview pixels: ${JSON.stringify(c2)}`);
  assertUnchanged(s2.base, s2.afterPreview, "preview2");
  assert.ok(s2.inter?.ok && s2.inter.version > p2.version, `intervening commit failed: ${JSON.stringify(s2.inter)}`);
  assert.equal(s2.stale?.ok, false, `expected stale commit rejection: ${JSON.stringify(s2.stale)}`);
  assertUnchanged(s2.afterInter, s2.afterStale, "stale commit");
  assert.deepEqual(s2.afterStaleRect.leaves?.["fill.color"], s1.committedRect.leaves?.["fill.color"]);

  // 3. Rejected preview isolation: proposed green rect + invalid delete must not leak to live doc or refs.
  const { returned: s3, images: img3 } = await runSdk(host, `
    const base = await snap(), tx = await iron.tx();
    const leak = tx.createNode(${JSON.stringify(compId)}, "rect", { name: "GreenLeak", x: 20, y: 20, width: 220, height: 140, fill: "#20c020" });
    tx.delete("#999999");
    const rejected = await tx.preview({ composition: ${JSON.stringify(compId)}, width: ${W}, height: ${H} });
    return { base, leakAlias: leak.alias, leakAfter: { id: leak.id ?? null, str: String(leak) }, rejected, afterReject: await snap(), foundLeak: await iron.find({ in: ${JSON.stringify(compId)}, name: "GreenLeak" }) };
  `);
  const p3: PreviewResult = s3.rejected;
  assert.ok(p3.ok === false && p3.version === s3.base.version && p3.image === undefined, `expected rejected preview: ${JSON.stringify(p3)}`);
  assert.equal(img3, undefined, `expected no images on rejected preview, got ${img3?.length}`);
  assert.ok(Array.isArray(p3.errors) && p3.errors.length > 0 && p3.errors.every((e) => typeof e === "string" && e.length > 0), `expected preview errors: ${JSON.stringify(p3)}`);
  assert.deepEqual(s3.leakAfter, { id: null, str: s3.leakAlias });
  assertUnchanged(s3.base, s3.afterReject, "rejected preview");
  assert.equal(s3.foundLeak.length, 0, `rejected preview leaked node: ${JSON.stringify(s3.foundLeak)}`);
  const kernel = await runSdk(host, `
    const tx = await iron.tx(), page = tx.createComposition('Kernel preview', '2d');
    const tile = tx.defineComponent('PreviewTile', { width: 120, height: 80, inputs: { span: 5 },
      outputs: { extent: 'number' }, kernel: 'defineModel(({ span }) => ({ outputs: { extent: span } }))' });
    const instance = tx.place(tile, page, { name: 'instance', inputs: { span: 100 } });
    tx.createNode(page, 'rect', { x: 5, y: 5, width: instance.out('extent'), height: 60, fill: '#00cc00' });
    return await tx.preview({ composition: page, width: ${W}, height: ${H} });
  `);
  assert.ok(kernel.returned.ok, JSON.stringify(kernel.returned));
  const pixels = decodeAndCount(attachedImage(kernel.returned.image, kernel.images));
  assert.ok(pixels.green > 1000, `missing instance kernel pixels: ${JSON.stringify(pixels)}`);
  assert.equal(host.takeLogs().errors.length, 0, "unexpected console/page errors");
  console.log(`PASS: tx.preview 2D pixels, isolation, refs, commit, stale guard, rejected isolation (p1=${JSON.stringify(c1)}, p2=${JSON.stringify(c2)})`);
} finally { await host.close().catch(() => {}); }
