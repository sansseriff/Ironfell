// player: a story that one plays, steps through and drags. `at` is a param, where a person put it; what has played since is added to it.
//   const t = player(ui, { at, last, pace: 0.2 });
//   return { outputs: { ...t.outputs }, actions: { ...t.actions, choose: (which) => t.from(0, which) }, scene: [ … t.p() … ] };
// p       how far along: 2.4 is in the third step
// k, f    which step that is, from 1 (0: before the first), and how much of it is over, up to 1
// from    a write that goes there and stops: { set: { at, … } }
// outputs last, played, label ('Play', 'Pause'): for std:button and std:slider. actions: play, on, back.
export const player = (ui, { at, last, pace = 0.32 }) => {
  const playing = ui.state(false), played = ui.state(0), p = ui.derived(() => Math.min(last(), Math.max(0, at() + played()))), plays = ui.derived(() => playing() && p() < last()), stop = () => playing.set(false);
  ui.tick((dt) => { played.update((s) => s + dt * pace); if (p() === last()) stop(); }, { while: plays });
  const go = (to, more) => { played.set(0); return { set: { at: Math.min(last(), Math.max(0, to)), ...more } }; }, k = ui.derived(() => Math.ceil(p() - 1e-9));
  return { p, k, f: ui.derived(() => k() ? p() - k() + 1 : 1), from: (to, more) => { stop(); return go(to, more); },
    outputs: { last, played, label: () => plays() ? 'Pause' : 'Play' },
    actions: { on: () => { stop(); return go(Math.floor(p() + 1.001)); }, back: () => { stop(); return go(Math.ceil(p() - 1.001)); }, play: () => { playing.set(!plays()); return go(plays() || p() < last() ? p() : 0); } } };
};
