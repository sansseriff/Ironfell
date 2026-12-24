/**
 * What each arm of the trial is told: the same task, the same scene types and three examples of the
 * same three models, in its own style. Today's text is cut from the SDK prompt, so it stays the real one.
 */
import { IRON_D_TS } from '../../../../../src-ui/model/code-prompt';
import { LIVE_EXAMPLES, LIVE_MODELS } from '../../../../../src-ui/model/live-prompt';
import { DT, tokenNames, type Style, type Task } from './subject';

const cut = (from: string, to: string) => {
  const a = IRON_D_TS.indexOf(from), b = IRON_D_TS.indexOf(to, a);
  if (a < 0 || b < 0) throw new Error(`the SDK prompt has no "${from}" … "${to}"`);
  return IRON_D_TS.slice(a, b);
};
const TODAY = cut('// ---- CODE MODELS', '// scene: keyed items'), TYPES = cut('// scene: keyed items', '\n};\n') + '\n};';
const change = (s: string, pairs: [string, string][]) => pairs.reduce((t, [a, b]) => { if (!t.includes(a)) throw new Error(`the scene types have no "${a}"`); return t.replace(a, b); }, s);
/** The types say how an action is called and what `ui.size` is: as the signal style has them. */
const LIVE_TYPES = change(TYPES, [
  ['action(args, inputs, state) gets key', 'action(args) gets key'],
  ['size: { width: number; height: number };', 'size(): { width: number; height: number };'],
  ['Include ...p.grid before', 'Include p.grid before'],
  ['// scene: keyed items,', '// Any property below may also be a function returning it, () => …, and is then live.\n// scene: keyed items,'],
]);

/** The examples of `live-prompt.ts` as they are written today. tests/signal-trial.test.ts compares them. */
export const RUN_EXAMPLES: string[] = [
  String.raw`function run({ gap, n, ov }, ui) {
  const scene = [ui.line({ key: 'rest', x1: 0, y1: 60, x2: ui.size.width || 400, y2: 60, stroke: '@grid' })], ys = [];
  for (let i = 0; i < n; i++) {
    const key = 'dot' + i, x = 16 + i * gap, y = ov[key]?.y ?? 60;     // manual override, else the computed rest
    ys.push(y);
    scene.push(ui.circle({ key, cx: x, cy: y, r: 8, fill: y === 60 ? '@series-1' : '@series-2', drag: { axis: 'y', drives: ui.override('ov', key, 'y'), value: y, snap: [60] } }));
    if (y !== 60) scene.push(ui.text({ key: key + '-off', x: x + 12, y, content: ui.fmt(60 - y, 0), fontSize: 11, fill: '@muted' }));
  }
  return { data: { spread: ys.length ? Math.max(...ys) - Math.min(...ys) : 0 }, scene };
}`,
  String.raw`const W = 400, H = 240;
defineModel({
  state: () => ({ ps: null, history: [0], t: null }),
  resetOn: ['seed', 'count'],                                // starts again when either changes
  actions: {
    toggle(args, inputs) { return { set: { running: !inputs.running } }; },
    stop(args, inputs, state) { for (let i = 0; i < state.ps.length; i += 4) state.ps[i + 2] = state.ps[i + 3] = 0; },
  },
  run({ count, speed, running, seed, t }, ui, state) {
    if (!state.ps) { // x, y, vx, vy of each, from the seed
      let s = seed * 7919 + 1;
      const rand = () => (s = (s * 48271) % 2147483647) / 2147483647;
      state.ps = Float32Array.from({ length: count * 4 }, (_, i) => i % 4 === 0 ? rand() * W : i % 4 === 1 ? rand() * H : rand() * 2 - 1);
    }
    const p = state.ps, dt = state.t === null ? 0 : t - state.t;    // t is the clock input, in seconds
    state.t = t;
    if (dt) {
      let n = 0;
      for (let i = 0; i < p.length; i += 4) for (const [a, end] of [[0, W], [1, H]]) {
        p[i + a] += p[i + a + 2] * speed * dt;
        if (p[i + a] < 0 || p[i + a] > end) { p[i + a] = Math.min(end, Math.max(0, p[i + a])); p[i + a + 2] *= -1; n++; }
      }
      state.history = [...state.history, state.history[state.history.length - 1] + n].slice(-200);
    }
    const history = state.history, hits = history[history.length - 1];
    const plot = ui.plot({ key: 'hits', box: [460, 20, 300, 200], x: { domain: [0, 200], label: 'frames' }, y: { domain: [0, Math.max(10, hits * 1.1)], label: 'wall hits' } });
    return { data: { hits, label: running ? 'Pause' : 'Play' }, scene: [
      ui.rect({ key: 'box', x: 0, y: 0, width: W, height: H, fill: '@surface', stroke: '@line', inert: true }),
      ui.points({ key: 'particles', diameter: 5, color: '@series-1', xy: Float32Array.from({ length: p.length / 2 }, (_, i) => p[(i >> 1) * 4 + i % 2]) }),
      ...plot.grid,
      plot.curve('curve', history.map((_, i) => i), history, { stroke: '@series-1' }),
    ] };
  },
});`,
  String.raw`const center = { tilt: 120, roll: 320 }, y0 = 120;
defineModel({
  state: { held: null },                                    // which dial the pointer has
  actions: {
    turn({ key, current: [x, y], phase }, inputs, state) {
      state.held = phase === 'move' ? key : null;
      return { set: { [key]: Math.atan2(y - y0, x - center[key]) } };   // a preview on 'move', kept on 'end', dropped on 'cancel'
    },
  },
  run(inputs, ui, state) {
    return { data: { sum: inputs.tilt + inputs.roll }, scene: Object.keys(center).flatMap(key => {
      const angle = inputs[key], x = center[key] + 70 * Math.cos(angle), y = y0 + 70 * Math.sin(angle);
      return [
        ui.circle({ key: key + '-rim', cx: center[key], cy: y0, r: 70, fill: 'none', stroke: '@grid', inert: true }),
        ui.line({ key: key + '-arm', x1: center[key], y1: y0, x2: x, y2: y, stroke: '@accent', strokeWidth: 2, inert: true }),
        ui.circle({ key, cx: x, cy: y, r: state.held === key ? 17 : 14, fill: '@accent', drag: { action: 'turn' } }),
        ui.text({ key: key + '-label', x: center[key], y: y0 + 100, textAnchor: 'middle', content: key + ' ' + ui.fmt(angle * 180 / Math.PI, 0) + '°', fill: '@ink' }),
      ];
    }) };
  },
});`,
];

const PREFACE = `You write code models for Iron, an editor where a page's drawings are computed by small JavaScript programs. A model gets named inputs, and gives a scene (keyed shapes) and named outputs. Below is how a model is written, then the task.

Reply with the model's whole source in one \`\`\`js block and nothing else. You have no tools. Everything the task asks for is measured: keys, positions, texts, colours and outputs as it says them, at the start and after any input, drag, press or clock step.`;

export const system = (style: Style): string => [
  PREFACE, style === 'live' ? LIVE_MODELS : TODAY, style === 'live' ? LIVE_TYPES : TYPES,
  ...LIVE_EXAMPLES.map((e, i) => `// ---- EXAMPLE ${i + 1}: ${e.title}\n// inputs: ${JSON.stringify(e.inputs)}\n${style === 'live' ? e.source : RUN_EXAMPLES[i]}`),
].join('\n\n');

export function ask(task: Task, style: Style): string {
  const running = 'running' in task.inputs;
  const clock = !task.clock ? '' : style === 'live'
    ? `\nThe clock: ui.tick${running ? ', while running() is true' : ''}. A step is about ${DT} seconds.`
    : `\nThe clock: there is one more input, t, the time in seconds. It starts at 0 and grows by about ${DT} a step${running ? '; while running is false it stands still' : ''}. The model also reruns, with the same t, when anything else changes.`;
  const given = style === 'live' ? 'outputs' : 'data';
  return `# ${task.title}\n\n${task.brief}${clock}\n${task.press ? `Buttons on the page call the action${task.press.length > 1 ? 's' : ''} ${[...new Set(task.press)].join(' and ')} with no arguments.\n` : ''}\nOutputs go in ${given}. Colours by token: ${tokenNames}.\nThe inputs at first: ${JSON.stringify(task.inputs)}`;
}

/** The source in a reply. */
export function sourceIn(reply: string): string {
  const blocks = [...reply.matchAll(/```(?:js|javascript)?\s*\n([\s\S]*?)```/g)].map((m) => m[1]);
  return blocks.sort((a, b) => b.length - a.length)[0] ?? reply;
}
