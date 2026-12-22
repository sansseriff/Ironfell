<script lang="ts">
  import { onMount } from "svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import { frameMode } from "../../runtime/frame_mode.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import FrameModeGraph from "./FrameModeGraph.svelte";

  import { recorder } from "../../runtime/frame_recorder.svelte";
  let scheduler = $state(false);
  const { windowMs, start, freeze, save } = recorder;
  let { ticks, pages, holds, end, dropped, selected, detail, error, running, armed, reason, saving, count, storageError } = $derived(recorder);
  onMount(recorder.attach);
  function pick(e: MouseEvent & {currentTarget: HTMLButtonElement}) {
    const r = e.currentTarget.getBoundingClientRect();
    const at = end-windowMs*(1-(e.clientX-r.left)/r.width);
    freeze(e.detail ? ticks.reduce((i,t,j) => Math.abs(t.at-at)<Math.abs(ticks[i].at-at)?j:i,0) : ticks.length-1);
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
    <Button small variant={detail?"primary":"outline"} aria-pressed={detail} onclick={recorder.toggleDetail}>Trace reads</Button>
    <Button small disabled={saving} variant={armed?"primary":"outline"} aria-pressed={armed} onclick={recorder.toggleBurst}>Catch bursts</Button>
    {#if frameMode.mode!=="off"}
      <Button small aria-pressed={scheduler} onclick={()=>scheduler=!scheduler}>{scheduler?"Hide scheduler":"Scheduler"}</Button>
    {/if}
    {#if dropped}{dropped} lost{/if}
  </section>
  <section>
    <Button small variant={saving?"primary":"outline"} aria-pressed={saving} onclick={recorder.auto}>Auto-save &gt;5 ms</Button>
    <Button small disabled={!count} onclick={()=>recorder.manage("export")}>Export saved ({count})</Button>
    <Button small disabled={!count} onclick={()=>recorder.manage("clear")}>Clear saved</Button>
  </section>
  {#if saving}
    {running?"Recording even with this panel closed.":"Paused. Resume to record."}
    Last 64 windows stored in this browser, including node names and pointer actions.
  {/if}
  {#if storageError}<p>Trace storage failed · {storageError}</p>{/if}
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
      <Button small disabled={selected<=0} onclick={()=>recorder.step(-1)}>Prev</Button>
      <Button small disabled={selected>=ticks.length-1} onclick={()=>recorder.step(1)}>Next</Button>
      <strong>#{current.tick} · {ms(current.ms)} ms · {["rAF","motion","ahead"][input[2]]}</strong>
    </section>
    {#if current.interaction}<p>{current.interaction}</p>{/if}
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
    <p>{w.projections} projections · {w.parts} parts · {w.leaf_patches} patches · {w.recordings} recordings · {w.placements} placements · {w.presents} presents requested</p>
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
