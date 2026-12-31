import type { Part } from './editor';
import type { NarrativeChange, NarrativeStep } from '../runtime/protocol.generated';

/** The text that is being read, for the timeline: its steps, what they change, and where its reader is. A narrative panel that is looked at puts itself here. */
export type Told = {
  source: string; steps: NarrativeStep[]; changes: NarrativeChange[]; parts: Part[];
  /** The step the reader is in, how far through it, and in how many seconds that is reached. */
  here: number; far: { to: number; in: number };
  go(n: number): void; stand(n: number, far: number): void; /** A change is done with this step, or goes back in it. */
  until(change: string, step: string): void;
  /** A step on or back; a paragraph on or back. */
  step(by: 1 | -1): void; part(by: 1 | -1): void;
};

let told = $state.raw<Told | null>(null);
export const telling = {
  get now() { return told; },
  show(t: Told) { told = t; },
  leave(source: string) { if (told?.source === source) told = null; },
};
