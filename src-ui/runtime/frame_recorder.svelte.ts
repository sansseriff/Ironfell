import { controllerManager } from "../controller-manager.svelte";
import { frameMode } from "./frame_mode.svelte";
import { FRAMES, Outcome, type FrameGraphSource } from "./frame_log";
import { archive, observeInput } from "./frame_archive";

// One owner for the engine ring, even when switching tabs or hiding the overlay.
function createRecorder() {
  type Tick = {
    interaction?: string; tick: number; at: number; ms: number; input: number[]; work: Record<string, number>;
    render: string[]; graph: string[]; changes: string[]; changed: number;
  };
  type Page = {at: number; interval: number};
  type Hold = {at: number; held: number; estimatedMiss: boolean};
  const windowMs = 6000;
  const origin = performance.timeOrigin;
  const ms = (v:number) => v.toFixed(2);
  let saving = $state(false), count = $state(0), storageError = $state("");
  function failed(e: unknown) { storageError = String(e); }
  async function manage(action:"export"|"clear"|"count") {
    try {
      const result = await archive(action);
      count = result.count;
      storageError = "";
      if (action==="export") download('{"engine":"iron_engine","thresholdMs":5,"windows":['+result.records.join(",")+"]}", "iron-slow");
    } catch(e) { failed(e); }
  }
  function auto() {
    saving = !saving;
    armed = false;
    storageError = "";
    start();
  }
  function attach() {
    void manage("count");
    if (!running) start();
    return () => { if (!saving) cleanup(); };
  }
  function settings() {
    return {engine:"iron_engine", runtime:controllerManager.runtimeMode, detail,
      units:"epoch ms for at, durations in ms, pointer in CSS px, no presentation measurement",
      input:["timeOrigin","startOffset","trigger (0 rAF, 1 motion, 2 ahead)","worker motion sequence","sent epoch","arrival epoch"]};
  }
  function download(json:string, prefix:string) {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([json],{type:"application/json"}));
    a.download = prefix+"-"+Date.now()+".json";
    a.click();
    setTimeout(()=>URL.revokeObjectURL(a.href),1000);
  }
  function save() {
    download(JSON.stringify({...settings(),reason,end,dropped,ticks,pages,holds}),"iron-trace");
  }
  let ticks = $state.raw<Tick[]>([]);
  let pages = $state.raw<Page[]>([]);
  let holds = $state.raw<Hold[]>([]);
  let end = $state(0), dropped = $state(0), selected = $state(-1);
  let detail = $state(false), error = $state("");
  let running = $state(false), armed = $state(false), reason = $state("");
  // A diagnostic trigger, independent of the scheduler's own predictions.
  function checkBurst() {
    if (!armed || pages.length < 12 || !ticks.length) return;
    const intervals = pages.map(p=>p.interval).sort((a,b)=>a-b);
    const period = intervals[Math.floor(intervals.length/2)];
    const slow = ticks.filter(t=>t.ms>period);
    const gaps = pages.filter(p=>p.interval>1.5*period);
    for (const series of [slow,gaps]) {
      const event = series.find((v,i)=>i>0 && v.at-series[i-1].at<=100);
      if (!event) continue;
      reason = (series===slow ? "Two long ticks" : "Two rAF gaps") + " within 100 ms · median rAF "+ms(period)+" ms";
      freeze(ticks.reduce((i,t,j)=>Math.abs(t.at-event.at)<Math.abs(ticks[i].at-event.at)?j:i,0));
      return;
    }
  }
  let cleanup = () => {};
  function start() {
    cleanup();
    const doc = controllerManager.docClient;
    const context = saving ? observeInput() : null;
    const metadata = settings();
    const owner = String(performance.now()) + Math.random();
    let alive = true, pending = false, last = 0, raf = 0;
    let samples: Page[] = [], waits: Hold[] = [];
    ticks = []; pages = []; holds = []; dropped = 0; selected = -1; error = "";
    reason = ""; running = true;
    function capture(batch:Tick[], lost:number) {
      if (!context) return;
      const slow = batch.filter(t=>t.ms>5);
      if (!slow.length) return;
      const from = slow[0].at-300;
      const recent = (v:{at:number})=>v.at>=from;
      const peak = slow.reduce((a,b)=>a.ms>b.ms?a:b);
      const record = {...metadata, session:owner, dpr:devicePixelRatio, viewport:[innerWidth,innerHeight], end:performance.timeOrigin+performance.now(),
        dropped:lost, slow:slow.map(t=>t.tick), peak:peak.tick,
        interactions:context.eventsSince(from), ticks:ticks.filter(t=>recent(t) && t.at<batch[0].at).concat(batch),
        pages:pages.filter(recent).concat(samples), holds:holds.filter(recent).concat(waits)};
      void archive("save",record).then(r=>count=r.count).catch(failed);
    }
    function sample(t: number) {
      if (last && samples.length < 2048) samples.push({at: origin+t, interval: t-last});
      last = t;
      raf = requestAnimationFrame(sample);
    }
    function hold({log}: FrameGraphSource) {
      if (!log.count || waits.length >= 2048) return;
      const i = (log.count-1) % FRAMES;
      waits.push({at: origin+log.vsync[i], held: log.held[i], estimatedMiss: log.outcome[i] === Outcome.Miss});
    }
    function fail(reason: unknown) {
      if (!alive) return;
      error = String(reason);
      cleanup();
    }
    async function read() {
      if (pending) return;
      pending = true;
      try {
        const result = await doc.frameTrace("read",owner);
        if (result) capture(result[0],result[1]);
        if (!alive) return;
        if (!result) throw Error("Recording interrupted. Resume to reconnect.");
        const [batch, lost]: [Tick[], number] = result;
        end = origin + performance.now();
        const recent = (v: Page | Tick | Hold) => v.at >= end-windowMs;
        ticks = ticks.concat(batch).filter(recent).slice(-2048);
        pages = pages.concat(samples).filter(recent).slice(-2048);
        holds = holds.concat(waits).filter(recent).slice(-2048);
        waits = []; samples = [];
        dropped += lost;
        checkBurst();
      } catch (e) { fail(e); }
      finally { pending = false; }
    }
    raf = requestAnimationFrame(sample);
    frameMode.graphs.add(hold);
    const timer = setInterval(read,250);
    cleanup = () => {
      if (!alive) return;
      alive = running = false;
      cancelAnimationFrame(raf);
      frameMode.graphs.delete(hold);
      clearInterval(timer);
      context?.stop();
      void doc.frameTrace("stop",owner).then(result=>{
        if (result) capture(result[0],result[1]);
      }).catch(e=>{ if (context) failed(e); });
    };
    void doc.frameTrace(detail ? "detail" : "start",owner).catch(fail);
  }
  function freeze(index: number) {
    cleanup();
    selected = Math.max(0,Math.min(ticks.length-1,index));
  }
  return {
    attach, start, freeze, manage, auto, save, windowMs,
    toggleDetail() { detail=!detail; start(); },
    toggleBurst() { armed=!armed; start(); },
    get ticks() { return ticks; },
    get pages() { return pages; },
    get holds() { return holds; },
    get end() { return end; },
    get dropped() { return dropped; },
    get selected() { return selected; },
    get detail() { return detail; },
    get error() { return error; },
    get running() { return running; },
    get armed() { return armed; },
    get reason() { return reason; },
    get saving() { return saving; },
    get count() { return count; },
    get storageError() { return storageError; },
    step(n:number) { selected+=n; },
  };
}
export const recorder = createRecorder();
