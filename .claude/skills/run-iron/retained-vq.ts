import { PageHost } from "./code-bench/page-host";
import { readFileSync, mkdirSync } from "node:fs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
const out = process.env.SHOT_ROOT || ".agents/retained-vq";
mkdirSync(out, { recursive: true });
for (const scene of [
  "html-filter",
  "react-battery",
  "three-beam",
  "three-heatsink",
]) {
  const host = await PageHost.launch();
  try {
    const page = host.page;
    await page.route("http://127.0.0.1:4319/pair", (r) =>
      r.fulfill({ status: 204 }),
    );
    await page.goto(
      (process.env.BASE || "http://localhost:5173/Ironfell/") +
        "?new=empty&showcase=0",
    );
    await page.waitForFunction(
      () => window.__documentOpened && window.__iron?.scope().current,
    );
    assert.equal(await host.eval("window.__iron.engine"), "retained");
    const root = process.env.VQ + "/vq-" + scene + "/arm-b";
    for (const turn of process.env.QUICK ? [2] : [1, 2]) {
      await host.ironStudy();
      await page.evaluate(
        (doc) => window.__iron.load(doc),
        readFileSync(root + "/turn-" + turn + ".json", "utf8"),
      );
      await page.waitForTimeout(2000);
      for (const width of process.env.QUICK ? [1600] : [1600, 900]) {
        await host.ironStudy(width, 1000);
        for (const colorScheme of process.env.QUICK
          ? ["light"]
          : ["light", "dark"]) {
          await page.emulateMedia({ colorScheme });
          await page.waitForTimeout(800);
          const name = scene + "-" + turn + "-" + width + "-" + colorScheme;
          await host.shot(out + "/" + name + ".png");
          const ref =
            root +
            "/vq-" +
            (turn === 1 ? "before" : "after") +
            "-" +
            (width === 1600 ? "wide" : "narrow") +
            "-" +
            colorScheme +
            ".png";
          const stats = execFileSync(
            "python3",
            [
              "-c",
              `
from PIL import Image,ImageChops,ImageStat
import sys,json
a,b=[Image.open(f).convert("RGB") for f in sys.argv[1:]]
assert abs(a.width-b.width)<=4 and abs(a.height-b.height)<=4
diff=ImageChops.difference(a,b)
mae=sum(ImageStat.Stat(diff).mean)/3
bad=sum(diff.convert("L").histogram()[32:])/(diff.width*diff.height)
print(json.dumps(dict(mae=round(mae,3),bad=round(bad,5))))
`,
              ref,
              out + "/" + name + ".png",
            ],
            { encoding: "utf8" },
          );
          const metrics = JSON.parse(stats);
          console.log(
            JSON.stringify({ engine: "iron_engine", name, ...metrics }),
          );
          assert.ok(metrics.mae < 3 && metrics.bad < 0.02, name + " " + stats);
        }
      }
    }
    assert.ok(
      !host.errors.some((e) =>
        /panicked at|GPUValidationError|uncaptured error/i.test(e),
      ),
    );
  } finally {
    await host.close();
  }
}
