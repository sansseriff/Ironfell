<script lang="ts">
  import { onMount } from "svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import { frameMode } from "../../runtime/frame_mode.svelte";
  import { FRAMES, Outcome, type FrameGraphSource } from "../../runtime/frame_log";
  import Button from "../../lib/ui/Button.svelte";
  import FrameModeGraph from "./FrameModeGraph.svelte";

  type Tick = {
    tick: number; at: number; ms: number; input: number[]; work: Record<string, number>;
    render: string[]; graph: string[]; changes: string[]; changed: number;
  };
  type Page = {at: number; interval: number};
  type Hold = {at: number; held: number; estimatedMiss: boolean};
  const windowMs = 6000;
  const origin = performance.timeOrigin;
  const doc = controllerManager.docClient;
  let ticks = $state.raw<Tick[]>([]);
  let pages = $state.raw<Page[]>([]);
  let holds = $state.raw<Hold[]>([]);
  let end = $state(0), dropped = $state(0), selected = $state(-1);
  let detail = $state(false), scheduler = $state(false), error = $state("");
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
    const owner = String(performance.now()) + Math.random();
    let alive = true, pending = false, last = 0, raf = 0;
    let samples: Page[] = [], waits: Hold[] = [];
    ticks = []; pages = []; holds = []; dropped = 0; selected = -1; error = "";
    reason = ""; running = true;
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
      void doc.frameTrace("stop",owner).catch(() => {});
    };
    void doc.frameTrace(detail ? "detail" : "start",owner).catch(fail);
  }
  onMount(() => { start(); return () => cleanup(); });
  function freeze(index: number) {
    cleanup();
    selected = Math.max(0,Math.min(ticks.length-1,index));
  }
  function pick(e: MouseEvent & {currentTarget: HTMLButtonElement}) {
    const r = e.currentTarget.getBoundingClientRect();
    const at = end-windowMs*(1-(e.clientX-r.left)/r.width);
    freeze(e.detail ? ticks.reduce((i,t,j) => Math.abs(t.at-at)<Math.abs(ticks[i].at-at)?j:i,0) : ticks.length-1);
  }
  function save() {
    const data = {engine:"iron_engine", runtime:controllerManager.runtimeMode, detail, reason, end, dropped,
      units:"epoch ms for at, durations in ms, no presentation measurement",
      input:["timeOrigin","startOffset","trigger (0 rAF, 1 motion, 2 ahead)","worker motion sequence","sent epoch","arrival epoch"],
      ticks,pages,holds};
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify(data)],{type:"application/json"}));
    a.download = "iron-trace-"+Math.floor(end)+".json";
    a.click();
    setTimeout(()=>URL.revokeObjectURL(a.href),1000);
  }
  const ms = (v:number) => v.toFixed(2);
  const sorted = $derived(ticks.map(t=>t.ms).sort((a,b)=>a-b));
  const pct = (p:number) => sorted[Math.ceil(sorted.length*p)-1] ?? 0;
  const maxGap = $derived(Math.max(0,...pages.map(p=>p.interval)));
  const scale = $derived(Math.max(1,pct(1),maxGap));
  const x = (at:number) => (400*(1+(at-end)/windowMs)).toFixed(1);
  const y = (v:number) => (80-78*v/scale).toFixed(1);
  const current = $derived(ticks[selected]);
  const nearby = $derived(current && pages.find(p=>p.at>=current.at));
  const nearbyHold = $derived(nearby && holds.find(h=>h.at===nearby.at));
  const phases = ["layout","graph","project","compose","spatial","submit"];
</script>

<div class="inspector canvas-ui" data-frame-graph data-frame-inspector onwheel={e=>e.stopPropagation()}>
  <header><strong>Engine · {controllerManager.runtimeMode}</strong>
    <Button small onclick={()=>running ? freeze(ticks.length-1) : start()}>{running?"Pause":"Resume"}</Button>
    <Button small disabled={!ticks.length} onclick={()=>freeze(ticks.findIndex(t=>t.ms===pct(1)))}>Slowest</Button>
    <Button small onclick={save}>Export</Button>
  </header>
  <section>
    <Button small variant={detail?"primary":"outline"} aria-pressed={detail} onclick={()=>{detail=!detail;start()}}>Trace reads</Button>
    <Button small variant={armed?"primary":"outline"} aria-pressed={armed} onclick={()=>{armed=!armed;start()}}>Catch bursts</Button>
    {#if frameMode.mode!=="off"}
      <Button small aria-pressed={scheduler} onclick={()=>scheduler=!scheduler}>{scheduler?"Hide scheduler":"Scheduler"}</Button>
    {/if}
    {#if dropped}{dropped} lost{/if}
  </section>
  {#if reason}<p>{reason} · nearest tick selected</p>
  {:else if armed}Freeze on two ticks over the median page interval or two gaps over 1.5× that interval within 100 ms.{/if}
  {#if error}<p>{error}</p>{/if}
  {#if scheduler && frameMode.mode!=="off"}
    <FrameModeGraph />
    Live estimates include release waits. Presentation is unknown.
  {/if}
  <p>6 s · {ticks.length} ticks · p50 {ms(pct(.5))} · p95 {ms(pct(.95))} · max {ms(pct(1))} ms</p>
  <button class="plot" disabled={!ticks.length} onclick={pick} aria-label="Freeze nearest engine tick">
    <svg viewBox="0 0 400 82" aria-hidden="true">
      <path stroke="var(--accent)" d={ticks.map(t=>'M'+x(t.at)+' 80V'+y(t.ms)).join('')} />
      <path stroke="var(--warning)" fill="none" d={pages.map((p,i)=>(i?'L':'M')+x(p.at)+' '+y(p.interval)).join('')} />
      <path stroke="var(--danger)" d={holds.filter(h=>h.estimatedMiss).map(h=>'M'+x(h.at)+' 0v5').join('')} />
      {#if current}<line stroke="var(--fg)" x1={x(current.at)} x2={x(current.at)} y2="82"/>{/if}
    </svg>
  </button>
  <span class="tick">Tick wall time</span> · <span class="page">Page rAF max {ms(maxGap)} ms</span>
  {#if holds.length} · <span class="miss">{holds.filter(h=>h.estimatedMiss).length} est. misses</span>{/if}
  {#if current}
    {@const w=current.work}
    {@const input=current.input}
    <section>
      <Button small disabled={selected<=0} onclick={()=>selected--}>Prev</Button>
      <Button small disabled={selected>=ticks.length-1} onclick={()=>selected++}>Next</Button>
      <strong>#{current.tick} · {ms(current.ms)} ms · {["rAF","motion","ahead"][input[2]]}</strong>
    </section>
    {#if nearby}Next page rAF interval {ms(nearby.interval)} ms{/if}
    {#if nearbyHold}<div>Page hold {ms(nearbyHold.held)} ms {nearbyHold.estimatedMiss?"· estimated miss":""}</div>{/if}
    {#if input[3]}<div>Motion #{input[3]} {input[4] ? "· transit "+ms(input[5]-input[4])+" ms":""} · queued {ms(current.at-input[5])} ms</div>{/if}
    <div class="stages">
      {#each phases as phase}
        {@const v=w[phase+"_ms"]}
        <span>{phase}</span><i style:width={100*v/Math.max(.001,current.ms)+"%"}></i><span>{ms(v)} ms</span>
      {/each}
    </div>
    Graph includes {ms(w.model_collect_ms)} ms collecting model replies.
    <div>Other tick work {ms(Math.max(0,current.ms-phases.reduce((sum,k)=>sum+w[k+"_ms"],0)))} ms</div>
    <p>{w.projections} projections · {w.leaf_patches} patches · {w.recordings} recordings · {w.placements} placements · {w.presents} presents requested</p>
    2D packed {w.batch_bytes} B · writes in bytes, raster {w.raster_bytes}, 3D {w.bytes}, points {w.point_bytes}
    {#if w.cameras || w.instances_3d || w.point_draws}
      <div>{w.cameras} cameras · {w.object_rows} object rows · {w.instances_3d} 3D instances · {w.point_instances} points</div>
    {/if}
    <p>{w.asks} model requests · {current.changed} changed leaves</p>
    {#each current.render as row}<div>{row}</div>{/each}
    {#if detail}
      <p>Changed leaves · first 24</p>
      {#each current.changes as row}<div>{row}</div>{/each}
      <p>Evaluations and queries · up to 48 · one observed read per evaluation when available</p>
      {#each current.graph as row}<div>{row}</div>{/each}
    {/if}
  {:else}
    <p>Select a tick to freeze all views’ measurements. Trace reads restarts capture with extra overhead. No GPU or display completion timing.</p>
  {/if}
</div>

<style>
  .inspector {
    position:absolute; bottom:38px; right:8px; width:410px; max-width:calc(100% - 16px);
    max-height:calc(100% - 48px); box-sizing:border-box; padding:10px;
    background:var(--raised); color:var(--fg-muted); border:1px solid var(--border-strong);
    border-radius:var(--radius); box-shadow:var(--menu-shadow); overflow:auto;
    pointer-events:auto; font:var(--text-sm)/1.5 system-ui; font-variant-numeric:tabular-nums;
    overflow-wrap:anywhere; overscroll-behavior:contain;
  }
  header,section {display:flex; flex-wrap:wrap; gap:5px; align-items:center; margin-bottom:6px}
  header {justify-content:space-between}
  section {margin-top:6px}
  strong,p {color:var(--fg)}
  p {margin:6px 0}
  .plot {display:block; width:100%; padding:0; background:var(--hover); border:none; cursor:crosshair}
  svg {display:block; width:100%}
  .tick {color:var(--accent)}
  .page {color:var(--warning)}
  .miss {color:var(--danger)}
  .stages {display:grid; grid-template-columns:60px 1fr 70px; align-items:center; gap:2px; margin:6px 0}
  i {background:var(--accent); height:6px}
  .inspector :global(.frame-graph) {position:static; box-shadow:none}
</style>
