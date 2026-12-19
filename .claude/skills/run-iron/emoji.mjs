import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const gfx = process.env.GFX ?? "webgpu",
  pair = process.env.WASM_PAIR;
const base = process.env.BASE ?? "http://localhost:5379/Ironfell/";
// Render actual editable SVG shapes alongside the installed COLR v1 font.
// The optional directory contains unmodified emoji_u*.svg files from Noto.
const names = process.env.GRADIENTS
  ? ["1f600", "1f680", "1f389", "1f525", "1f98b", "1f30d"]
  : ["1f984", "1f680", "1f41d", "1f422", "1f98b", "1f33b"];
const files = await Promise.all(
  names.map(async (c) => {
    const file = "emoji_u" + c + ".svg";
    if (process.env.SVG_DIR)
      return Bun.file(process.env.SVG_DIR + "/" + file).text();
    const res = await fetch(
      "https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.042/svg/" +
        file,
    );
    assert.ok(res.ok, file);
    return res.text();
  }),
);
const browser = await chromium.launch({
  executablePath:
    process.env.CHROME ??
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({
    viewport: { width: 1680, height: 1000 },
    deviceScaleFactor: Number(process.env.DPR ?? 1),
    colorScheme: "light",
  });
  const errors = [],
    loaded = new Set();
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (
      /panicked at|validation error|path tessellation failed|caught rendering error/i.test(
        m.text(),
      )
    )
      errors.push(m.text().slice(0, 350));
  });
  page.on("response", (r) => {
    if (r.url().includes("/fonts/emoji/")) console.log(r.url(), r.status());
  });
  if (pair)
    for (const file of ["ironfell.js", "ironfell_bg.wasm"])
      await page.route("**/" + gfx + "/" + file + "*", (route) => {
        if (new URL(route.request().url()).searchParams.has("url"))
          return route.continue();
        loaded.add(file);
        return route.continue({
          url: new URL(
            ".agents/coax-pair/" + pair + "/" + gfx + "/" + file,
            base,
          ).href,
        });
      });
  await page.goto(base + "?demo&showcase=0&gfx=" + gfx);
  await page.waitForFunction(
    () =>
      window.__iron &&
      window.__documentOpened &&
      !document.querySelector(".loading"),
  );
  await page.waitForTimeout(1200);
  if (pair) assert.equal(loaded.size, 2);
  await page.evaluate(() => window.__iron.raster(false));
  const rows = [
    ["😀", "🚀", "🎉", "🔥", "🦋", "🌍"],
    ["🥰", "👋🏽", "👩🏾‍🚀", "🏳️‍🌈", "🇧🇷", "🇯🇵"],
  ];
  let xml =
    '<edit><composition id="$sheet" name="emoji" notation="free" dims="2d"/><rect in="$sheet" x="0" y="0" w="960" h="600" fill.color="#ffffff"/>';
  for (const [j, row] of rows.entries())
    for (const [i, s] of row.entries())
      xml +=
        '<text in="$sheet" x="' +
        (12 + 157 * i) +
        '" y="' +
        (20 + 180 * j) +
        '" content="' +
        s +
        '" font.size="112"/>';
  for (const [i, svg] of files.entries()) {
    xml +=
      '<import-svg in="$sheet" x="' +
      (22 + 157 * i) +
      '" y="396">' +
      svg.slice(svg.indexOf("<svg")) +
      "</import-svg>";
  }
  const result = await page.evaluate(
    (x) => window.__iron.edit(x),
    xml + "</edit>",
  );
  assert.ok(result.ok, JSON.stringify(result.errors));
  const cuts = result.summary.filter((line) => line.includes("<cut>"));
  if (process.env.GRADIENTS) console.log(cuts);
  else assert.deepEqual(cuts, []);
  await page.evaluate(
    () =>
      window.__dock.addPanel({
        id: "emoji",
        component: "view",
        title: "Emoji",
        params: { spec: { source: "emoji", notation: "composition" } },
        position: { referencePanel: "viewer", direction: "within" },
      }).id,
  );
  await page.waitForTimeout(3000);
  const panel = page.locator('[data-panel-id="emoji"]');
  const box = await panel.boundingBox();
  const shot = await page.screenshot({
    clip: { x: box.x, y: box.y, width: 960, height: 548 },
    path: (process.env.OUT ?? "/tmp/emoji-" + (pair ?? gfx)) + ".png",
  });
  const { counts, samples } = await page.evaluate(async (bytes) => {
    const img = await createImageBitmap(
      new Blob([new Uint8Array(bytes)], { type: "image/png" }),
    );
    const ctx = new OffscreenCanvas(img.width, img.height).getContext("2d");
    ctx.drawImage(img, 0, 0);
    const d = img.width / 960;
    const counts = [8, 187, 387].map((y) =>
      Array.from({ length: 6 }, (_, i) => {
        const data = ctx.getImageData(
          (157 * i + 8) * d,
          y * d,
          148 * d,
          150 * d,
        ).data;
        let count = 0;
        for (let k = 0; k < data.length; k += 4)
          if (
            Math.max(...data.subarray(k, k + 3)) -
              Math.min(...data.subarray(k, k + 3)) >
            45
          )
            count++;
        return count / (d * d);
      }),
    );
    const samples = [
      [666, 266],
      [675, 278],
      [868, 215],
      [871, 267],
    ].map(([x, y]) =>
      Array.from(ctx.getImageData(x * d, y * d, 1, 1).data.slice(0, 3)),
    );
    return { counts, samples };
  }, Array.from(shot));
  console.log(counts);
  assert.ok(
    counts.flat().every((n) => n > 500),
    "blank or monochrome emoji",
  );
  // Interior colors and the transparent margin from the Vello reference.
  // A source-over substitution still yields a colorful but incorrect flag.
  const reference = [
    [254, 226, 0],
    [0, 158, 62],
    [255, 255, 255],
    [187, 0, 44],
  ];
  samples.forEach((rgb, i) =>
    assert.ok(
      rgb.every((v, c) => Math.abs(v - reference[i][c]) <= 5),
      "flag composite sample " + i + " was " + rgb,
    ),
  );
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
