// A visible expression reads a resting page. Only its changed inputs count.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const page = await browser.newPage({
    viewport: { width: 1680, height: 1000 },
    deviceScaleFactor: Number(process.env.DPR ?? 2),
  });
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.addInitScript(() => {
    window.reads = [];
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (m, ...args) {
      if (m.fn === "narrative_value") reads.push(m.args[0]);
      if (m.fn === "narrative_values") reads.push("all");
      return post.call(this, m, ...args);
    };
  });
  await page.goto((process.env.BASE ?? "http://localhost:5385/Ironfell/") + "?new=empty&layout=default");
  await page.waitForFunction(() => window.__documentOpened && __iron.engine === "retained");
  const edit = async (xml) => {
    const r = await page.evaluate((xml) => __iron.edit("<edit>" + xml + "</edit>"), xml);
    assert(r.ok, JSON.stringify(r.errors));
    return r.aliases;
  };
  const { $a: a, $b: b } = await edit(
    '<composition name="rest"><rect id="$a" x="10" y="20" w="40" h="60"/><rect id="$b" x="{= $a.transform2d.x * 2}" w="40" h="60"/></composition>',
  );
  const x = b + ".transform2d.x",
    y = a + ".transform2d.y",
    w = a + ".size.w";
  const markdown =
    `Top :val{${x}} and :val{${y}}. Again :val{${x}}.` + "\n\nMore text.".repeat(60) + `\n\nBottom :val{${w}}`;
  const n = await page.evaluate(
    (markdown) => __iron.command({ op: "narrative_create", name: "marks", markdown, actor: "human" }),
    markdown,
  );
  assert(n.ok, n.error);
  await page.evaluate(
    (source) =>
      __dock
        .addPanel({
          id: "marks",
          component: "view",
          title: "Marks",
          params: { spec: { source, notation: "narrative" } },
          position: { referencePanel: "layers", direction: "within" },
        })
        .api.setActive(),
    n.id,
  );
  const check = async (expected, keys) => {
    await page.waitForTimeout(250);
    const { text, calls } = await page.evaluate(() => ({
      text: [...document.querySelectorAll(".nb-value")].map((e) => e.textContent),
      calls: reads.splice(0),
    }));
    assert.deepEqual(calls.sort(), keys.map((k) => "fmt(" + k + ")").sort(), JSON.stringify({ text, calls, errors }));
    for (const [i, value] of Object.entries(expected)) assert.equal(text[i], value);
  };
  await check({ 0: "20", 1: "20", 2: "20" }, [x, y]);
  const scrub = (phase, token, value) =>
    page.evaluate((c) => __iron.command(c), {
      op: "inspect_scrub",
      node: a,
      leaf: "transform2d.y",
      phase,
      token,
      value,
      options: "{}",
    });
  const start = await scrub("begin", 0, 20);
  assert(start.ok, start.error);
  assert((await scrub("move", start.token, 31)).ok);
  // Nobody is using the narrative, so it holds still, and nothing came of it.
  await check({ 1: "20" }, []);
  assert((await scrub("cancel", start.token, 0)).ok);
  await check({ 1: "20" }, []);
  // In use, it follows.
  await page.locator('[data-view="marks"] p').first().click({ position: { x: 5, y: 8 } });
  await page.waitForTimeout(250);
  await page.evaluate(() => void reads.splice(0));
  const again = await scrub("begin", 0, 20);
  assert((await scrub("move", again.token, 31)).ok);
  await check({ 1: "31" }, [y]);
  assert((await scrub("cancel", again.token, 0)).ok);
  await check({ 1: "20" }, [y]);
  await edit(`<set id="${a}" h="61"/>`);
  await check({}, []);
  await edit(`<set id="${a}" x="15"/>`);
  await check({ 0: "30", 1: "20", 2: "30" }, [x]);
  await page.evaluate(() => __iron.undo());
  await check({ 0: "20", 2: "20" }, [x]);
  await page.locator(".nb-value").last().scrollIntoViewIfNeeded();
  await check({ 3: "40" }, [w]);
  await edit(`<set id="${a}" x="25" w="45"/>`);
  await check({ 3: "45" }, [w]);
  await page.evaluate(() => __dock.getPanel("layers").api.setActive());
  await page.waitForTimeout(200);
  await edit(`<set id="${a}" w="52"/>`);
  await check({}, []);
  await page.evaluate(() => __dock.getPanel("marks").api.setActive());
  await page.waitForTimeout(250);
  await page.locator(".nb-value").first().scrollIntoViewIfNeeded();
  await page.waitForTimeout(250);
  assert.equal(await page.locator(".nb-value").first().textContent(), "50");
  assert.deepEqual(errors, []);
  console.log("PASS iron_engine visible marks, duplicate reads, sleeping formula, undo, scroll, tab hide and return");
} finally {
  await browser.close();
}
