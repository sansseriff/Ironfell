#!/usr/bin/env bun
/**
 * Zero-spend live end-to-end smoke test suite for `vfs-svelte` (`.iron.svelte` + `models/*.ts`)
 * and `vfs-tx` (`iron_run` + `models/*.ts`) against a real Iron WASM page.
 */
import { parse } from "svelte/compiler";
import { PageHost } from "../page-host";
import { IronVfs } from "./vfs-tools";
import { diffIronSvelte } from "./diff-svelte";

const BASE_URL = "http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0";

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

async function openIronPage(port: number): Promise<PageHost> {
  const host = await PageHost.launch({ size: "2240x1100@1" });
  host.serve(port);
  await host.goto(BASE_URL, "window.__iron && window.__iron.code");
  for (let i = 0; i < 60; i++) {
    const ok = await host.eval(`return (await window.__iron.view({ fidelity: "summary" })).includes("composition")`).catch(() => false);
    if (ok) break;
    await new Promise((r) => setTimeout(r, 200));
  }
  await host.ironStudy();
  return host;
}

async function testVfsSvelte() {
  console.log("\n=== 1. Testing vfs-svelte (.iron.svelte + models/*.ts + components/*.iron.svelte + iron_inspect/patch) ===");
  const host = await openIronPage(5391);
  try {
    const vfs = new IronVfs("vfs-svelte", {
      saveDoc: () => host.eval(`return await window.__iron.save()`),
      runCode: (js) => host.eval(`return await window.__iron.code.run(${JSON.stringify(js)})`),
      evalPage: (js) => host.eval(js),
    });

    // 1. Initial ls & read
    const ls0 = await vfs.ls();
    assert(ls0.files.some((f) => f.path === "main.iron.svelte"), "initial main.iron.svelte exists");
    const r0 = await vfs.read("main.iron.svelte");
    parse(r0.content.replace(/^\s*\d+\s*\|\s?/gm, ""), { modern: true });
    console.log("  [OK] 1. Initial main.iron.svelte projected & parsed with Svelte 5");

    // 2. Stage component kernel & create components/Stage.iron.svelte
    const stageKernel = `export default function run({ R, C }, ui) {
  const fc = 1 / (2 * Math.PI * (R || 10) * 1e3 * (C || 10) * 1e-9);
  return {
    data: { fc },
    scene: [
      ui.rect({ key: "box", x: 0, y: 0, width: 140, height: 60, rx: 6, fill: "#f8f9fa", stroke: "#adb5bd", strokeWidth: 1 }),
      ui.text({ key: "lbl", x: 10, y: 20, content: "fc=" + ui.fmt(fc, 0) + " Hz", fontSize: 12, fill: "#212529" }),
    ],
  };
}`;
    const st1 = await vfs.write({ path: "models/stage-kernel.ts", content: stageKernel });
    assert(st1.ok && st1.staged, "stage-kernel.ts staged");

    const stageSvelte = `<script lang="ts">
  import stageKernel from "../models/stage-kernel.ts";
  let { R = 10, C = 10 } = $props();
</script>
<Component width={140} height={60}>
  <CodeModel name="kernel" inputs={{ R, C }} run={stageKernel} outputs={["fc"]} draw />
</Component>
`;
    const compRes = await vfs.write({ path: "components/Stage.iron.svelte", content: stageSvelte, label: "define Stage" });
    assert(compRes.ok, `Stage.iron.svelte failed: ${JSON.stringify(compRes)}`);

    const ls1 = await vfs.ls();
    assert(ls1.files.some((f) => f.path === "components/Stage.iron.svelte"), "components/Stage.iron.svelte projected");
    const stageKernelFile = ls1.files.find((f) => f.kind === "model" && f.path.includes("stage"));
    assert(stageKernelFile, `stage kernel projected as live model (files: ${ls1.files.map((x) => x.path).join(", ")})`);

    // Verify projected Stage.iron.svelte parses with Svelte 5 AND produces 0 ops on no-op!
    const snap1 = await vfs.snapshot();
    const projStage = snap1.files.get("components/Stage.iron.svelte")!.content;
    parse(projStage, { modern: true });
    const stageNoop = diffIronSvelte("components/Stage.iron.svelte", projStage, projStage, snap1, "noop", { isComponent: true });
    assert(stageNoop.opCount === 0, `Stage no-op should emit 0 ops, got ${stageNoop.opCount}: ${stageNoop.summary}`);
    console.log("  [OK] 2. components/Stage.iron.svelte defined, projected, parsed, 0-op round-trip verified");

    // 3. Stage models/sim.ts & write main.iron.svelte importing Stage + sim + open Plot
    const simSource = `export default function run({ r, ov }, ui) {
  const factor = 10;
  const xs = [1, 2, 3, 4, 5];
  const ys = xs.map((x) => x * (r || 10) + factor);
  return {
    data: { peak: ys[ys.length - 1], plot: xs.map((x, i) => ({ x, y: ys[i] })) },
    scene: [
      ui.rect({ key: "bg", x: 0, y: 0, width: 200, height: 60, fill: "#eef2ff" }),
      ui.circle({ key: "dot1", cx: 40, cy: 30, r: 8, fill: "#1c7ed6" }),
    ],
  };
}`;
    await vfs.write({ path: "models/sim.ts", content: simSource });

    const mainSvelte = `<script lang="ts">
  import { Slider, Readout, Button, Plot, PlotLine, PlotAxis } from "iron/std";
  import Stage from "./components/Stage.iron.svelte";
  import simRun from "./models/sim.ts";
  let ov = $overrides();
</script>
<Page name="main">
  <Stack name="root" flexDirection="row" gap={20} padding={16}>
    <Stack name="controls" flexDirection="column" gap={12} width={320}>
      <Slider bind:ref={rSlider} name="rSlider" label="R" level={10} min={1} max={50} step={1} unit={1} readout suffix=" kΩ" width={260} />
      <Stage name="s1" R={rSlider.out("value")} C={10} />
      <Readout name="peakReadout" label="Peak" value={sim.out("peak")} fontSize={24} />
      <Button name="resetBtn" label="Reset Overrides" target={ov} to={"{}"} width={160} />
    </Stack>
    <Stack name="visuals" flexDirection="column" gap={12}>
      <CodeModel name="sim" inputs={{ r: rSlider.out("value"), ov }} run={simRun} width={220} height={70} />
      <Plot name="mainPlot" width={480} height={260} data={sim.out("plot")} xKey="x" title="Response">
        <PlotLine name="yLine" dataKey="y" stroke="#1c7ed6" strokeWidth={2} />
        <PlotAxis name="refAxis" axis="y" at={30} label="ref" />
      </Plot>
    </Stack>
  </Stack>
</Page>
`;
    const mainRes = await vfs.write({ path: "main.iron.svelte", content: mainSvelte, label: "initial main" });
    assert(mainRes.ok, `main.iron.svelte failed: ${JSON.stringify(mainRes)}`);
    assert(!mainRes.codeModels?.some((m: any) => m.status === "error"), `code model error: ${JSON.stringify(mainRes.codeModels)}`);
    console.log(`  [OK] 3. main.iron.svelte mounted Stage + sim + Plot (${mainRes.opCount} ops, all codeModels ready)`);

    // 4. Read back projected main.iron.svelte -> verify valid Svelte 5 & 0-op round-trip!
    const snap2 = await vfs.snapshot();
    const projMain = snap2.files.get("main.iron.svelte")!.content;
    parse(projMain, { modern: true });
    const mainNoop = diffIronSvelte("main.iron.svelte", projMain, projMain, snap2, "noop");
    assert(mainNoop.opCount === 0, `main.iron.svelte no-op emitted ${mainNoop.opCount} ops: ${mainNoop.summary.join(", ")}`);
    await vfs.read("main.iron.svelte"); // record hash
    console.log(`  [OK] 4. Projected main.iron.svelte (${projMain.length} chars) parsed cleanly & emitted 0 ops on no-op`);

    // 5. Grep across virtual files
    const g1 = await vfs.grep("factor|PlotLine|stage-kernel");
    assert(g1.matches.some((m) => m.startsWith("models/sim.ts:")), "grep matched models/sim.ts");
    assert(g1.matches.some((m) => m.startsWith("main.iron.svelte:")), "grep matched main.iron.svelte");
    assert(g1.matches.some((m) => m.startsWith("components/Stage.iron.svelte:")), "grep matched Stage.iron.svelte");
    console.log(`  [OK] 5. iron_grep matched across models/*.ts, components/*.iron.svelte, and main.iron.svelte (${g1.matches.length} hits)`);

    // 6. Surgical 1-line iron_edit on models/sim.ts (no full rewrite!)
    const edModel = await vfs.edit({
      path: "models/sim.ts",
      oldString: "const factor = 10;",
      newString: "const factor = 100;",
      label: "bump factor",
    });
    assert(edModel.ok, `edit models/sim.ts failed: ${JSON.stringify(edModel)}`);
    const peakCheck = await host.eval(`
      const idx = await window.__iron.code.index();
      const sim = idx.codeModels.find((c) => c.name === "sim");
      const full = await window.__iron.code.get(sim.id);
      return full.data?.peak;
    `);
    assert(peakCheck === 150, `expected updated peak=150 (5*10+100), got ${peakCheck}`);
    console.log("  [OK] 6. Surgical 1-line iron_edit on models/sim.ts updated live peak 60 -> 150");

    // 7. Simulate human canvas edits -> test staleness rejection AND human-edit preservation!
    const humanIds = await host.eval(`return await window.__iron.code.run(${JSON.stringify(`
      const idx = await iron.index();
      const page = idx.compositions.find((c) => c.name.toLowerCase() === "main").id;
      const plot = idx.placed.find((p) => p.def === "std:plot");
      const ro = idx.placed.find((p) => p.def === "std:readout");
      const sl = idx.sliders[0];
      const tx = await iron.tx();
      tx.set(plot.id, { title: "Human-Restyled Plot" });
      tx.reparent(ro.id, page);
      tx.set(ro.id, { position: "absolute", x: 980, y: 560 });
      tx.setParam(sl.id, 25);
      await tx.commit("human edits");
      return { plotId: plot.id, roId: ro.id, slId: sl.id };
    `)})`);
    const h = humanIds.returned;

    // 7a. Blind iron_write before re-reading MUST be refused!
    let refused = false;
    try {
      await vfs.write({ path: "main.iron.svelte", content: projMain });
    } catch (e: any) {
      refused = /changed since your last read/i.test(e.message);
    }
    assert(refused, "blind iron_write after human edit was not refused!");

    // 7b. iron_edit matching the human-changed Plot title MUST fail with stale hint!
    let staleHint = false;
    try {
      await vfs.edit({ path: "main.iron.svelte", oldString: 'title="Response"', newString: 'title="Agent Title"' });
    } catch (e: any) {
      staleHint = /changed externally/i.test(e.message);
    }
    assert(staleHint, "stale iron_edit on human-edited line did not produce stale hint!");

    // 7c. Surgical iron_edit on an UNTOUCHED section (adding a <Text> inside controls) MUST preserve all 3 human edits!
    const edSafe = await vfs.edit({
      path: "main.iron.svelte",
      oldString: `      <Button`,
      newString: `      <Text name="note" content="Added safely" fontSize={13} />\n      <Button`,
      label: "add note text",
    });
    assert(edSafe.ok && edSafe.opCount === 1, `safe edit failed or emitted wrong opCount: ${JSON.stringify(edSafe)}`);
    const noteId = edSafe.ids?.note;
    assert(noteId, `expected new Text id in edSafe.ids, got ${JSON.stringify(edSafe.ids)}`);

    // Verify all 3 human edits survived untouched!
    const survived = await host.eval(`return await window.__iron.code.run(${JSON.stringify(`
      const idx = await iron.index();
      const plot = idx.placed.find((p) => p.id === ${JSON.stringify(h.plotId)});
      const ro = await iron.get(${JSON.stringify(h.roId)});
      const sl = idx.sliders.find((s) => s.id === ${JSON.stringify(h.slId)});
      return {
        title: plot?.inputs?.title,
        roX: ro?.leaves?.["transform2d.x"]?.resolved,
        roY: ro?.leaves?.["transform2d.y"]?.resolved,
        slVal: sl?.value,
      };
    `)})`);
    assert(survived.returned.title === "Human-Restyled Plot", `human plot title lost: ${JSON.stringify(survived.returned)}`);
    assert(Math.abs(survived.returned.roX - 980) < 5 && Math.abs(survived.returned.roY - 560) < 5, `human readout pos lost: ${JSON.stringify(survived.returned)}`);
    assert(Math.abs(survived.returned.slVal - 25) < 0.01, `human slider value lost: ${JSON.stringify(survived.returned)}`);
    console.log("  [OK] 7. Staleness guard rejected blind overwrite + stale edit; untouched iron_edit preserved 3/3 human edits!");

    // 8. ID-based iron_inspect + iron_patch
    const insp = await vfs.inspect({ depth: 4, includeBounds: true });
    assert(typeof insp.outline === "string" && insp.outline.includes(noteId), "iron_inspect returned live outline with noteId");
    const pat = await vfs.patch({ ops: [{ op: "set", id: noteId, props: { content: "Patched by ID" } }], label: "patch note" });
    assert(pat.ok, `iron_patch failed: ${JSON.stringify(pat)}`);
    const afterPatchRead = await vfs.read("main.iron.svelte");
    assert(afterPatchRead.content.includes("Patched by ID"), "iron_patch change immediately reflected in main.iron.svelte");
    console.log("  [OK] 8. iron_inspect + ID-based iron_patch worked and reflected live in main.iron.svelte");

    // 9. Deletion via iron_edit on main.iron.svelte
    const noteLine = afterPatchRead.content
      .replace(/^\s*\d+\s*\|\s?/gm, "")
      .split("\n")
      .find((l) => l.includes(noteId));
    assert(noteLine, "could not find noteLine to delete");
    const delRes = await vfs.edit({ path: "main.iron.svelte", oldString: noteLine + "\n", newString: "", label: "delete note" });
    assert(delRes.ok && delRes.opCount === 1 && delRes.summary[0].startsWith("delete "), `delete edit failed: ${JSON.stringify(delRes)}`);
    console.log(`  [OK] 9. Deleting a line via iron_edit emitted exact tx.delete (${delRes.summary.join(", ")})`);
  } finally {
    await host.close().catch(() => {});
  }
}

async function testVfsTx() {
  console.log("\n=== 2. Testing vfs-tx (tx.* + shared models/*.ts VFS + iron_inspect) ===");
  const host = await openIronPage(5392);
  try {
    const vfs = new IronVfs("vfs-tx", {
      saveDoc: () => host.eval(`return await window.__iron.save()`),
      runCode: (js) => host.eval(`return await window.__iron.code.run(${JSON.stringify(js)})`),
      evalPage: (js) => host.eval(js),
    });

    // Stage a model file with iron_write
    const bodeSrc = `export default function run({ gain }, ui) {
  const offset = 3;
  return { data: { out: (gain || 2) + offset }, scene: [ui.text({ key: "t", x: 10, y: 10, content: "v=" + ((gain || 2) + offset), fontSize: 16 })] };
}`;
    const st = await vfs.write({ path: "models/bode.ts", content: bodeSrc });
    assert(st.ok && st.staged, "vfs-tx staged models/bode.ts");

    // Run tx.* script that consumes vfs.read("models/bode.ts")
    const map = await vfs.modelSourceMap();
    const txScript = `
      const __vfsModels = ${JSON.stringify(map)};
      const vfs = { read: (p) => __vfsModels[p] };
      const idx = await iron.index();
      const page = idx.compositions[0].id;
      const tx = await iron.tx();
      const sl = tx.place("std:slider", page, { name: "gain", inputs: { label: "Gain", level: 5, min: 0, max: 10, unit: 1 } });
      const cm = tx.createCodeModel(page, { name: "bode", inputs: { gain: sl.out("value") }, source: vfs.read("models/bode.ts") });
      return await tx.commit("mount bode from vfs");
    `;
    const runRes = await host.eval(`return await window.__iron.code.run(${JSON.stringify(txScript)})`);
    assert(runRes.ok, `vfs-tx iron_run failed: ${JSON.stringify(runRes)}`);

    // Verify models/bode.ts is now a LIVE writable model, grep works, and 1-line iron_edit updates it!
    const ls = await vfs.ls();
    const liveBode = ls.files.find((f) => f.path === "models/bode.ts" && f.kind === "model");
    assert(liveBode && liveBode.nodeId, `models/bode.ts not promoted to live model: ${JSON.stringify(ls.files)}`);
    const gr = await vfs.grep("const offset");
    assert(gr.matches.length === 1 && gr.matches[0].startsWith("models/bode.ts:"), "vfs-tx grep matched");

    const ed = await vfs.edit({ path: "models/bode.ts", oldString: "const offset = 3;", newString: "const offset = 30;" });
    assert(ed.ok, `vfs-tx edit models/bode.ts failed: ${JSON.stringify(ed)}`);
    const outVal = await host.eval(`
      const full = await window.__iron.code.get(${JSON.stringify(liveBode.nodeId)});
      return full.data?.out;
    `);
    assert(outVal === 35, `expected out=35 (5+30), got ${outVal}`);
    const insp = await vfs.inspect({ id: liveBode.nodeId });
    assert(insp.id === liveBode.nodeId && insp.node, "vfs-tx iron_inspect worked");
    console.log("  [OK] 10. vfs-tx staged -> iron_run vfs.read() -> live models/bode.ts -> grep -> 1-line iron_edit (out 8 -> 35) -> inspect!");
  } finally {
    await host.close().catch(() => {});
  }
}

async function main() {
  await testVfsSvelte();
  await testVfsTx();
  console.log("\nALL 10 VFS SMOKE TESTS PASSED!");
  process.exit(0);
}

main().catch((e) => {
  console.error("\nSMOKE FAILED:", e);
  process.exit(1);
});
