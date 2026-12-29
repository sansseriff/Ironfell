/**
 * A program run beside the document, for a script to ask what it does
 * (`iron.trial`): any inputs, any step of a walkthrough, an action, some time.
 * Nothing of it is written, drawn or kept.
 */
import { compile, wire } from './live';
import { HEAD } from './link';
import { hexColour, tokensOf } from './scene';

/** A leaf of Iron's as a program names it. What is not here has the last part of its own name. */
const NAMES: Record<string, string> = {
  'size.w': 'width', 'size.h': 'height', 'corners.tl': 'rx', 'fill.color': 'fill', 'stroke.color': 'stroke', 'stroke.width': 'strokeWidth', 'stroke.dash': 'strokeDasharray',
  'path.d': 'd', 'text.anchor': 'textAnchor', 'text.baseline': 'dominantBaseline', 'font.size': 'fontSize', 'font.weight': 'fontWeight',
};
const named = (leaf: string, kind: string) => (kind === 'circle' && leaf.startsWith('radius.') ? 'r' : NAMES[leaf] ?? leaf.split('.').at(-1)!);

/** The modules that come with `source`, by name. */
export const foundIn = (source: string): Record<string, string> => (source.startsWith(HEAD) ? JSON.parse(source.slice(HEAD.length, source.indexOf('\n'))) : {});

/** `source` with other modules than the library's, or more: what is to be tried before it is written. */
export function withModules(source: string, more: Record<string, string> = {}): string {
  if (!Object.keys(more).length) return source;
  return `${HEAD}${JSON.stringify({ ...foundIn(source), ...more })}\n${source.startsWith(HEAD) ? source.slice(source.indexOf('\n') + 1) : source}`;
}

export type Shape = { kind: string; [property: string]: unknown };

export function trial(source: string, inputs: Record<string, unknown>, ui: { tokens: [string, string][]; size?: unknown }) {
  const m = wire(compile(source), { ...inputs, _ui: ui }), theme = tokensOf(ui.tokens);
  const flush = () => { const f = m.flush(); if (f.errors) throw new Error(f.errors.join('; ')); };
  flush();
  const self = {
    get outputs(): Record<string, any> { return { ...m.outputs }; },
    get shapes(): Record<string, Shape> {
      return Object.fromEntries([...m.records.values()].map(({ id: _id, key, inert: _inert, drag: _drag, kind, ...leaves }) => [key, {
        kind, opacity: 1, ...Object.fromEntries(Object.entries(leaves).filter(([k, v]) => v !== undefined && !/^corners\.(tr|br|bl)$/.test(k)).map(([k, v]) => [named(k, kind), v])),
      }]));
    },
    set(change: Record<string, unknown>) { m.set(change); flush(); return self; },
    act(name: string, args: Record<string, unknown> = {}) { const wrote = m.act(name, args); if (wrote) m.set(wrote); flush(); return wrote ?? {}; },
    tick(seconds = 1 / 60) { for (let left = seconds; left > 1e-9 && m.running(); left -= 1 / 60) { m.tick(Math.min(left, 1 / 60)); flush(); } return self; },
    color: (c: string) => hexColour(c, undefined, theme),
  };
  return self;
}
