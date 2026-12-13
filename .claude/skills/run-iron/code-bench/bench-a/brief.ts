/**
 * Everything the fresh agent is given, and nothing else (README "What the agent gets").
 * The system prompt is the shared VFS one (`../vfs/prompts.ts`, the same for both arms
 * and every benchmark); the brief below is the only task text. It names the symptom and
 * the constraints the colleague would state, never the element, the axis or the size of
 * the error: those are the oracle (oracle.ts).
 */
export const BRIEF = `You are picking up a colleague's Iron document. You have never seen it and there is no other context: find out what it is from the document itself.

The laser spot is not centred on the detector. One optical element on the bench is misaligned. Find it and correct it without moving the detector, and keep everything else the colleague set up.

Then add a side view of the bench, kept in sync with the optics as they change, that shows the person what was wrong and why it moved the spot.

When you are done, reply with a short note: what was wrong, how you found it, and what you changed.`;
