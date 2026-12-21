// Diagnostic only. One JSON record per slow poll, bounded even under continuous load.
// Store the previous context with each record so eviction never strands references.
const limit = 64;
let database: Promise<IDBDatabase> | undefined;
function open() {
  return database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open("iron-frame-traces", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("windows", {autoIncrement:true});
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}
export async function archive(action: "save"|"clear"|"export"|"count", data?: unknown) {
  const db = await open();
  return new Promise<{count:number; records:string[]}>((resolve,reject) => {
    const tx = db.transaction("windows", action==="save" || action==="clear" ? "readwrite" : "readonly");
    const store = tx.objectStore("windows");
    const result = {count:0, records:[] as string[]};
    tx.onabort = () => reject(tx.error ?? Error("Trace storage aborted"));
    tx.oncomplete = () => resolve(result);
    if (action==="save") store.add(JSON.stringify(data));
    if (action==="clear") store.clear();
    if (action==="export") {
      const all = store.getAll();
      all.onsuccess = () => result.records = all.result;
    }
    const keys = store.getAllKeys();
    keys.onsuccess = () => {
      const excess = keys.result.length-limit;
      if (action==="save" && excess>0) store.delete(IDBKeyRange.upperBound(keys.result[excess-1]));
      result.count = Math.min(keys.result.length,limit);
    };
  });
}

// No typed text, key values, arbitrary HTML or document snapshots.
export function observeInput() {
  const events: {at:number; action:string; panel:string; control:string; x:number; y:number}[] = [];
  const listeners = new AbortController();
  const active = new Map<number, (typeof events)[number]>();
  window.addEventListener("blur",()=>active.clear(),{signal:listeners.signal});
  function record(e: MouseEvent) {
    if (e instanceof PointerEvent && (e.type==="pointerup" || e.type==="pointercancel")) active.delete(e.pointerId);
    const el = e.target;
    if (!(el instanceof Element) || el.closest("[data-frame-inspector],[data-frame-graph-toggle]")) return;
    const control = el.closest("[aria-label],button,[role],input,select");
    events.push({
      at: performance.timeOrigin + e.timeStamp,
      action:e.type, panel:el.closest("[data-panel-id]")?.getAttribute("data-panel-id") ?? "",
      control:(control?.getAttribute("aria-label") || control?.getAttribute("role") || control?.tagName || el.tagName).slice(0,80),
      x:e.clientX, y:e.clientY,
    });
    if (e instanceof PointerEvent && e.type==="pointerdown") active.set(e.pointerId, events[events.length-1]);
    if (events.length>128) events.shift();
  }
  for (const event of ["pointerdown","pointerup","pointercancel","wheel","click"] as const)
    window.addEventListener(event,record,{capture:true, passive:true, signal:listeners.signal});
  return {eventsSince(from:number) {
    return [...active.values()].filter(e=>e.at<from).concat(events.filter(e=>e.at>=from));
  }, stop:()=>listeners.abort()};
}
