// Narrow transport experiment. One JS worker, no Store, Wasm, GPU or frame clock.
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
});
try {
  const page = await browser.newPage();
  const runs = await page.evaluate(async () => {
    function producer() {
      let x, y, vx, vy, stride;
      onmessage = ({ data: { capacity, count, mode, buffer } }) => {
        if (capacity !== undefined) {
          stride = capacity > count ? Math.floor(capacity / count) : 1;
          x = new Float32Array(capacity);
          y = new Float32Array(capacity);
          vx = new Float32Array(capacity);
          vy = new Float32Array(capacity);
          for (let i = 0; i < capacity; i++) {
            x[i] = (i % 127) / 127;
            y[i] = (i % 79) / 79;
            vx[i] = 0.5;
            vy[i] = -0.8;
          }
          postMessage(null);
          return;
        }
        const start = performance.now();
        for (let j = 0; j < count; j++) {
          const i = j * stride;
          x[i] += vx[i] / 120;
          y[i] += vy[i] / 120;
          if (x[i] >= 1 || x[i] <= 0) vx[i] *= -1;
          if (y[i] >= 1 || y[i] <= 0) vy[i] *= -1;
        }
        const step = performance.now() - start;
        // Publish the active rows in a deterministic order. The producer retains simulation state.
        const out = mode === "json" ? new Float32Array(2 * count) : new Float32Array(buffer);
        if (stride !== 1) {
          for (let j = 0; j < count; j++) {
            out[j] = x[j * stride];
            out[j + count] = y[j * stride];
          }
        } else {
          out.set(x.subarray(0, count));
          out.set(y.subarray(0, count), count);
        }
        if (mode === "json") postMessage({ step, text: JSON.stringify(Array.from(out)) });
        else postMessage({ step, buffer }, [buffer]);
      };
    }
    const url = URL.createObjectURL(
      new Blob(["(" + producer.toString() + ")()"], { type: "text/javascript" }),
    );
    const worker = new Worker(url);
    const send = (data, transfer = []) =>
      new Promise((resolve, reject) => {
        worker.onmessage = (e) => resolve(e.data);
        worker.onerror = (e) => reject(Error(e.message));
        worker.postMessage(data, transfer);
      });
    const rows = [];
    for (const [capacity, count] of [
      [0, 0],
      [1, 1],
      [160, 160],
      [100000, 160],
      [10000, 10000],
      [100000, 100000],
    ]) {
      const golden = [];
      for (const mode of ["json", "transfer", "transfer", "json"]) {
        await send({ capacity, count });
        const samples = [];
        let buffer = new ArrayBuffer(count * 8);
        let wall = 0,
          step = 0,
          bytes = 0,
          checksum = 0;
        const n = 20;
        for (let i = -5; i < n; i++) {
          const start = performance.now();
          const result =
            mode === "json" ? await send({ count, mode }) : await send({ count, mode, buffer }, [buffer]);
          buffer = mode === "json" ? Float32Array.from(JSON.parse(result.text)).buffer : result.buffer;
          const elapsed = performance.now() - start;
          const values = new Float32Array(buffer);
          if (values.length !== 2 * count) throw Error("length");
          // Compare every coordinate, in order, to the first JSON window.
          const bits = new Uint32Array(buffer);
          if (!golden[i + 5]) golden[i + 5] = bits.slice();
          else
            for (let j = 0; j < bits.length; j++)
              if (bits[j] !== golden[i + 5][j]) throw Error("row mismatch");
          if (i >= 0) {
            samples.push(elapsed);
            wall += elapsed;
            step += result.step;
            bytes += mode === "json" ? result.text.length : buffer.byteLength;
            for (const v of values) checksum += v;
          }
        }
        if (
          !Number.isFinite(checksum) ||
          (rows.at(-1)?.capacity === capacity &&
            rows.at(-1)?.count === count &&
            checksum !== rows.at(-1).checksum)
        )
          throw Error("payload");
        rows.push({
          capacity,
          count,
          mode,
          n,
          samples,
          wall: wall / n,
          step: step / n,
          bytes: bytes / n,
          checksum,
        });
      }
    }
    worker.terminate();
    URL.revokeObjectURL(url);
    return rows;
  });
  console.log(JSON.stringify({ browser: browser.version(), runs }));
} finally {
  await browser.close();
}
