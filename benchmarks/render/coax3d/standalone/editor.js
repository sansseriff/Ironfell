// Development-only takeover. The editor remains authoritative. Return a
// single guarded transaction so another edit can never be overwritten.
export async function open(iron, running) {
  if (document.querySelector("[data-retained-view]")) throw Error("retained view already open");
  const { instance } = await iron.command({ op: "version" });
  const doc = await iron.save();
  const { version } = JSON.parse(doc);
  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "position:fixed;inset:0;width:100%;height:100%;background:white;touch-action:none;z-index:2147483647";
  canvas.tabIndex = 0;
  canvas.dataset.retainedView = "";
  const worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
  let seq = 0,
    active,
    closed = false;
  const pending = new Map();
  const events = new AbortController();
  const close = () => {
    if (closed) return;
    running(true);
    events.abort();
    worker.terminate();
    canvas.remove();
    closed = true;
    for (const p of pending.values()) p.reject(Error("closed"));
    pending.clear();
  };
  const call = (op, ...args) =>
    new Promise((resolve, reject) => {
      if (closed) return reject(Error("closed"));
      pending.set(++seq, { resolve, reject });
      worker.postMessage({ id: seq, op, args });
    });
  const size = () => [innerWidth, innerHeight].map((x) => Math.max(1, Math.round(x * devicePixelRatio)));
  const [w, h] = size();
  canvas.width = w;
  canvas.height = h;
  const surface = canvas.transferControlToOffscreen();
  await new Promise((resolve, reject) => {
    worker.onerror = (e) => {
      close();
      reject(Error(e.message));
    };
    worker.onmessage = ({ data }) => {
      if (data.initError) {
        close();
        return reject(Error(data.initError));
      }
      if (data === "ready") return resolve();
      const p = pending.get(data.id);
      pending.delete(data.id);
      if (data.error) p.reject(Error(data.error));
      else p.resolve(data.result);
    };
    worker.postMessage({ canvas: surface, doc, viewport: [0, 0, w, h] }, [surface]);
  });
  const input = (kind, x = 0, y = 0, value = Date.now()) =>
    call("input", kind, x * devicePixelRatio, y * devicePixelRatio, value);
  await input("zoom", 0, 0, devicePixelRatio);
  running(false);
  document.body.append(canvas);
  canvas.style.outline = "none";
  canvas.focus({ preventScroll: true });
  const apply = async () => {
    const ops = JSON.parse(await call("operations", version));
    if (ops.length) {
      const tx = { actor: "human", ts: Date.now(), label: "Retained view edits", ops };
      running(true);
      try {
        const result = await iron.command({
          op: "apply",
          instance,
          expect_version: version,
          transaction_json: JSON.stringify(tx),
        });
        if (!result.ok) throw Error(JSON.stringify(result));
      } catch (e) {
        if (!closed) running(false);
        throw e;
      }
    }
    close();
  };
  const on = (target, name, fn) =>
    target.addEventListener(name, fn, { signal: events.signal, capture: true, passive: false });
  on(window, "resize", () => call("resize", ...size()));
  on(canvas, "wheel", (e) => {
    e.preventDefault();
    input("zoom", e.clientX, e.clientY, Math.exp(-e.deltaY * 0.002));
  });
  on(canvas, "pointerdown", (e) => {
    if (active) return;
    canvas.setPointerCapture(e.pointerId);
    active = {
      id: e.pointerId,
      kind: e.button === 1 || e.shiftKey ? Promise.resolve("pan") : input("down", e.clientX, e.clientY),
    };
  });
  on(canvas, "pointermove", async (e) => {
    if (active?.id !== e.pointerId) return;
    const kind = await active.kind;
    if (kind === "pan" || kind === "orbit") input(kind, e.movementX, e.movementY);
    else input("move", e.clientX, e.clientY);
  });
  for (const name of ["pointerup", "pointercancel", "lostpointercapture"])
    on(canvas, name, (e) => {
      if (active?.id !== e.pointerId) return;
      const gesture = active;
      active = null;
      gesture.kind.then(() => input(name === "pointerup" ? "up" : "cancel"));
    });
  on(window, "keydown", (e) => {
    e.stopImmediatePropagation();
    if (e.key === "Escape") {
      if (active) {
        active = null;
        input("cancel");
      } else close();
    } else if (e.metaKey || e.ctrlKey) {
      if (e.key.toLowerCase() === "z") {
        e.preventDefault();
        input(e.shiftKey ? "redo" : "undo");
      }
      if (e.key === "Enter") {
        e.preventDefault();
        apply().catch(console.error);
      }
    }
  });
  return {
    apply,
    close,
    input,
    take: () => call("take"),
    inspect: async () => JSON.parse(await call("inspect")),
    save: () => call("save"),
    edit: (xml) => call("edit", xml, Date.now()),
  };
}
