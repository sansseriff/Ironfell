// Four things that happen at the edge between Rust and JavaScript: each step with where it goes, what is decided there and by which rule. What the
// parts hold at each step is not written here: it is read from the recording.
import { recorded } from 'edge recorded';

export const blocks = [
  { id: 'you', name: 'You', line: 'A hand on a slider, a click' },
  { id: 'screen', name: 'What you see', line: 'The page, frame by frame' },
  { id: 'document', name: 'Document', line: 'What is written down' },
  { id: 'graph', name: 'Graph', line: 'What follows from it, and who reads whom' },
  { id: 'desk', name: 'Who goes', line: 'The line for programs' },
  { id: 'picture', name: 'Picture', line: 'What will be drawn' },
  { id: 'a', name: 'Program A', line: 'v = pitch × gap, drawn as a bar' },
  { id: 'given', name: 'Given', line: 'What programs gave, for others to read' },
  { id: 'b', name: 'Program B', line: 'w = u + 1. It writes a label' },
];
export const links = [
  ['you', 'document'], ['you', 'desk'], ['document', 'graph'], ['graph', 'desk', 'both'], ['desk', 'document'], ['graph', 'picture'], ['picture', 'screen'],
  ['desk', 'a', 'both'], ['desk', 'b', 'both'], ['a', 'given'], ['given', 'b'],
];
export const places = { web: { name: 'Web',
  lanes: [
    { id: 'you', name: 'You', line: 'and the page', box: [40, 68, 236, 548] },
    { id: 'rust', name: 'Rust', line: 'the engine’s thread. It decides who runs', box: [336, 68, 892, 548] },
    { id: 'js', name: 'JavaScript', line: 'the programs’ thread. It runs what it is handed', box: [1320, 68, 530, 548] },
  ],
  at: { you: [54, 118, 208], screen: [54, 356, 208], document: [350, 118, 196], graph: [606, 118, 250], desk: [996, 246, 218], picture: [606, 440, 250], a: [1334, 118, 226], given: [1620, 280, 216], b: [1334, 424, 226] } } };

const none = '–', and = (l) => l.join(', ') || none;
/** What each part says, of one moment of the recording. */
const rows = (r, w) => ({
  document: { pitch: `pitch = ${r.pitch}`, gap: 'gap = 5' },
  graph: { ap: `A.pitch ${r.pitch}, for batch ${r.ap}`, v: r.v ? `A.v: what batch ${r.v} gave` : 'A.v: lost', u: r.u ? `B.u → A.v of batch ${r.u}` : 'B.u: fails, as A.v does', total: `total = 2 × B.w = ${r.total}` },
  desk: { work: `has work: ${and(r.work)}`, out: `out: ${r.out ? `batch ${r.out[0]}, ${r.out[1]}` : none}`, acts: `clicks waiting: ${r.acts.length || none}`, a: `A was last handed ${r.handed}` },
  picture: { bar: `bar ${r.bar} wide`, label: `“${r.label}”` },
  a: w.a ? { pitch: `pitch ${w.a.pitch}`, v: `v ${w.a.v}`, clicks: `clicks ${w.a.clicks}` } : { pitch: 'pitch: gone', v: 'v: gone', clicks: 'clicks: gone' },
  b: w.b ? { u: `u ${w.b.u}`, w: `w ${w.b.w}` } : { u: 'u: gone', w: 'w: gone' },
  given: { v: 'A.v' in w.given ? `A.v = ${w.given['A.v']}` : 'A.v: gone', w: 'B.w' in w.given ? `B.w = ${w.given['B.w']}` : 'B.w: gone' },
});

// A step: [Rust's moment, the worker's, where it goes, what goes, what is said, the question, [who, why, what comes of it, whether it does]…, the rule]. `*`: a frame is drawn.
const told = {
  slide: { name: 'A slider moves', lead: 'A reads pitch and gives v. B reads A’s v, and gives w. The formula total reads B’s w. Now pitch goes from 2 to 3.', steps: [
    [1, 0, 'you document graph', 'pitch = 3', 'The edit goes into the graph. The graph knows by number who reads pitch.', 'Who hears of it?', [['A.pitch', 'reads pitch', 'is another, for batch 3', 1], ['A.gap, A.angle', 'read something else', 'are not looked at', 0], ['total', 'reads something else', 'is not looked at', 0]], 'A change goes straight to its readers. Nothing is searched for.'],
    [4, 0, 'graph desk', 'A has work', 'A cannot run here. The graph notes that A has work, and goes on.', 'May A go at once?', [['Formulas', 'work here, in Rust', 'first', 1], ['A', 'works elsewhere', 'after them', 0]], 'What Rust can work out itself never waits for a program.'],
    [5, 0, 'desk a', 'pitch 3', 'Batch 3 leaves. It is remembered under “out” until its answer comes.', 'What is A told?', [['pitch', 'for batch 3. A was last handed 1', 'goes along', 1], ['gap, angle', 'older than what A was handed', 'stay: A has them', 0]], 'What a program knows is told by numbers. No copy of it is kept.'],
    [5, 6, '+a', '', 'A has signals of its own. pitch is one, and what reads it runs.', 'What runs in A?', [['v', 'reads pitch', 'runs: 15', 1], ['the bar’s width', 'reads v', 'runs: 15', 1], ['clicks', 'reads nothing', 'stands', 0]], 'In a program too, only what reads a changed signal runs.'],
    [8, 7, 'a desk', 'width 15; v is another', 'A answers in 70 bytes.', 'Which values cross?', [['the bar’s width', 'Rust draws it', 'crosses: 15', 1], ['v', 'only program B reads it', 'stays. Rust hears that it is another', 0]], 'A value that only programs read stays with the program that made it.'],
    [9, 7, 'desk graph picture', 'width 15', 'The width goes to the bar. And A.v is now what batch 3 gave.', 'Whose input is another now?', [['B.u', 'points to A.v, and that has a new number', 'is another: B has work', 1], ['total', 'reads B.w, which is as it was', 'stands', 0]], 'Another number is another value. Rust has never seen the 15.'],
    [13, 7, 'desk b', 'u → A.v', 'Batch 4 leaves, with a pointer in it and no number.', 'Who goes now?', [['B', 'stands behind A, which has answered', 'goes', 1], ['A', 'has no work', 'rests', 0]], 'A program goes after everything it reads. So it never mixes old and new.'],
    [13, 14, 'given b', '15', 'B follows the pointer, in its own thread, and finds 15.', 'What runs in B?', [['w', 'reads u', 'runs: 16', 1], ['the label', 'reads u', 'runs: “A gives 15”', 1]], 'The value is read where it is.'],
    [17, 15, 'b desk graph picture', 'w 16, “A gives 15”', 'This time a value crosses, and total follows at once.', 'Which values cross?', [['w', 'the formula total reads it, in Rust', 'crosses: 16', 1], ['the label', 'Rust draws it', 'crosses', 1]], 'A value goes to Rust only if something there needs it.'],
    [21, 15, 'picture screen *', 'one frame', 'Bar, label and total change together, in the frame in which the hand moved.', 'Draw now?', [['Batches 3 and 4', 'both answered in time', 'in this frame', 1]], 'Rust waits for programs until 8 ms of its frame are over, and no longer.'],
  ] },
  late: { name: 'An answer comes late', lead: 'The same, but the worker is slow this time, and the hand goes on moving.', steps: [
    [1, 0, 'you document graph', 'pitch = 3', 'As before: A has another input.', 'Who hears of it?', [['A.pitch', 'reads pitch', 'is another, for batch 3', 1]], 'A change goes straight to its readers. Nothing is searched for.'],
    [5, 0, 'graph desk a', 'pitch 3', 'Batch 3 leaves.', 'What is A told?', [['pitch', 'for batch 3. A was last handed 1', 'goes along', 1]], 'What a program knows is told by numbers. No copy of it is kept.'],
    [7, 0, '+desk *', '', 'No answer yet. The page is drawn as it was, and says that A is pending.', 'Wait longer?', [['The frame', '8 ms of it are over', 'is drawn without A', 1], ['A', 'is still at work', 'may answer later', 0]], 'Rust waits for programs until 8 ms of its frame are over, and no longer.'],
    [10, 0, 'you document graph desk', 'pitch = 4', 'The hand has moved on. A has work again, while batch 3 is still away.', 'May A go again?', [['A, with 4', 'batch 3 is still out', 'waits', 0]], 'One batch is out at a time. Twenty moves of a hand meanwhile become one.'],
    [14, 12, 'a desk graph picture', 'width 15', 'The answer to batch 3. It is right for what it was asked: pitch 3.', 'Is it too late?', [['Batch 3', 'is the one that is out', 'counts', 1], ['Any other number', 'nobody waits for it', 'would be dropped', 0]], 'An answer counts for the batch it was for, however late it is.'],
    [18, 12, 'desk b', 'u → A.v', 'Now both have work, and one has to be first.', 'Who goes first?', [['B', 'follows from the answer that just came', 'goes', 1], ['A, with 4', 'its work is newer', 'waits', 0]], 'What follows from an answer is finished first. Else a slow A that is dragged on would hold up B for good.'],
    [22, 20, 'b desk graph picture screen *', 'w 16, “A gives 15”', 'Bar, label and total agree again: all are of pitch 3.', 'Which values cross?', [['w', 'the formula total reads it, in Rust', 'crosses: 16', 1], ['the label', 'Rust draws it', 'crosses', 1]], 'A value goes to Rust only if something there needs it.'],
    [26, 27, 'desk a', 'pitch 4', 'Batch 5. Now A learns of the 4.', 'Who goes now?', [['A', 'nothing before it is unfinished', 'goes', 1]], 'One batch is out at a time.'],
    [30, 28, 'a desk graph picture', 'width 20', 'A answers with 20.', 'Whose input is another now?', [['B.u', 'points to A.v, and that has a new number', 'is another: B has work', 1]], 'Another number is another value.'],
    [34, 35, 'desk b', 'u → A.v', 'Batch 6.', 'Who goes now?', [['B', 'stands behind A, which has answered', 'goes', 1]], 'A program goes after everything it reads.'],
    [38, 36, 'b desk graph picture screen *', 'w 21, “A gives 20”', 'The page has caught up with the hand.', 'Anything left?', [['A and B', 'have answered the newest event', 'rest', 1]], 'With nothing to do, no frame is drawn.'],
  ] },
  click: { name: 'A click that writes', lead: 'A has an action: it counts the click, which is its own affair, and sets pitch to one more, which is the document’s.', steps: [
    [1, 0, 'you desk', 'a click', 'The click waits in a line that all programs share.', 'When is it done?', [['The click', 'nothing before it is unfinished', 'is next', 1]], 'Actions are done one at a time, in the order they were called. So two clicks add two.'],
    [5, 0, 'desk a', 'the click', 'Batch 3 carries the click and nothing else.', 'What is A told?', [['the click', 'is first in the line', 'goes along', 1], ['pitch, gap, angle', 'A has them', 'stay', 0]], 'What a program knows is told by numbers. No copy of it is kept.'],
    [5, 6, '+a', '', 'The action runs. A has counted, and wants pitch to be 3.', 'What has changed?', [['clicks', 'is A’s own state', 'is 1', 1], ['pitch', 'belongs to the document', 'is still 2 for A', 0]], 'A program never holds a value that the document does not have.'],
    [8, 7, 'a desk document', 'set pitch = 3', 'The answer is a wish. Rust carries it out, as one step of undo.', 'May it be written?', [['pitch', 'not edited since the click', 'is written: 3', 1], ['If it had been', 'the edit came later', 'the edit would stand, and clicks go back to 0', 0]], 'The last thing a person did counts.'],
    [13, 7, 'document graph desk a', 'pitch 3', 'From here it is as if a hand had moved the slider. Batch 4 tells A what became of its wish.', 'What is A told?', [['pitch', 'for batch 4. A was last handed 3', 'goes along', 1]], 'The document has the last word. Had it a limit of 2.5, A would be told 2.5.'],
    [13, 14, '+a', '', 'Now A runs with the value that counts.', 'What runs in A?', [['v', 'reads pitch', 'runs: 15', 1], ['the bar’s width', 'reads v', 'runs: 15', 1]], 'Only what reads a changed signal runs.'],
    [17, 15, 'a desk graph picture', 'width 15', 'The bar has its width, and B has work.', 'Whose input is another now?', [['B.u', 'points to A.v, and that has a new number', 'is another: B has work', 1]], 'Another number is another value.'],
    [21, 22, 'desk b', 'u → A.v', 'Batch 5.', 'Who goes now?', [['B', 'stands behind A, which has answered', 'goes', 1]], 'A program goes after everything it reads.'],
    [25, 23, 'b desk graph picture screen *', 'w 16, “A gives 15”', 'One click, three batches, one step of undo.', 'Anything left?', [['A and B', 'have answered the newest event', 'rest', 1]], 'With nothing to do, no frame is drawn.'],
  ] },
  hang: { name: 'A program never ends', lead: 'A has a fault: with pitch at 90 it loops for ever. It has been clicked once, so clicks is 1.', steps: [
    [1, 0, 'you document graph', 'pitch = 90', 'Nobody can know that this is a bad value.', 'Who hears of it?', [['A.pitch', 'reads pitch', 'is another, for batch 6', 1]], 'A change goes straight to its readers.'],
    [5, 0, 'graph desk a', 'pitch 90', 'Batch 6 leaves. With it is kept which event was the newest: number 2.', 'What is A told?', [['pitch', 'newer than what A was handed', 'goes along', 1]], 'What a program knows is told by numbers.'],
    [5, 0, '+a *', '', 'A runs, and does not come back. The page is drawn as it was, and stays alive.', 'Wait longer?', [['The frame', '8 ms of it are over', 'is drawn without A', 1], ['A', 'the same function for 250 ms', 'will be stopped', 0]], 'A program can hold up itself, and never the page.', { a: { v: 'v: loops for ever' } }],
    [8, 7, 'a desk graph', 'the worker is lost', 'It is ended, and all that was only there is gone: signals, state, what was given. Rust still has the picture.', 'Whose fault is it?', [['A', 'its function was running', 'is to blame, for event 2', 0], ['B', 'reads A.v, which is lost', 'keeps its picture, and says why', 0]], 'Before a function runs, the worker writes down whose it is.'],
    [12, 7, 'you document graph', 'pitch = 4', 'The hand has moved on, and that is event 3.', 'Is A tried again?', [['A', 'event 3 is newer than the one it failed on', 'yes', 1], ['Without that', 'it would only fail again', 'no', 0]], 'What takes the worker down does so once, until something it reads is another.'],
    [16, 7, 'graph desk a', 'all of A', 'A new worker knows nothing. Batch 7 brings A’s source and all its inputs.', 'What is A told?', [['Everything', 'this A was never handed anything', 'goes along', 1]], 'Nothing has to be cleaned up after a loss: to one that is new, all is newer.'],
    [16, 17, '+a', '', 'A is set up. v is 20. But clicks is 0 again.', 'What comes back?', [['pitch, gap, angle', 'are in the document', 'come back', 1], ['clicks', 'was only in the worker', 'is lost', 0]], 'State that only a program has goes with its worker. What must last belongs in the document.'],
    [20, 18, 'a desk graph picture', 'width 20', 'The bar is the same bar, with a new width.', 'Whose input is another now?', [['B.u', 'A.v is there again', 'is good: B has work', 1]], 'What failed because of another is good again with it.'],
    [25, 26, 'desk b', 'all of B', 'B was lost through no fault of its own. Batch 8 brings all of it.', 'Who goes now?', [['B', 'stands behind A, which has answered', 'goes', 1]], 'A program goes after everything it reads.'],
    [29, 27, 'b desk graph picture screen *', 'w 21, “A gives 20”', 'All is well again, except for the clicks.', 'Anything left?', [['A and B', 'have answered the newest event', 'rest', 1]], 'With nothing to do, no frame is drawn.'],
  ] },
};
export const flows = Object.entries(told).map(([id, { name }]) => ({ id, name }));

/** The part that decides, by what is asked. */
const decides = { 'Who hears of it?': 'graph', 'May A go at once?': 'graph', 'Whose input is another now?': 'graph', 'May it be written?': 'desk', 'What runs in A?': 'a', 'What runs in B?': 'b', 'What has changed?': 'a', 'What comes back?': 'a', 'Whose fault is it?': 'desk' };

/** A story as `diagram` and the page want it. */
export const story = (id) => {
  const { name, lead, steps } = told[id], of = recorded[id], moment = (r, w) => [of[r].r, of[w].w], sees = ([r]) => ({ pitch: r.pitch, bar: r.bar, label: r.label, total: r.total });
  let [r0, w0] = moment(0, 0), seen = sees([r0]);
  const out = [{ say: lead, rows: rows(r0, w0), marked: [], lit: [], seen, pitch: r0.pitch }];
  for (const [r, w, way, packet, say, ask, of, rule, over = {}] of steps) {
    const [now, worker] = moment(r, w), frame = way.includes('*'), path = way.replace(/[+*]/g, ' ').trim().split(/\s+/), was = out.at(-1).rows, is = rows(now, worker);
    // What a program works out is given to others when its answer is on its way, and not before.
    if (/^What runs/.test(ask)) is.given = was.given;
    for (const b in over) Object.assign(is[b], over[b]);
    if (frame) seen = sees([now]);
    out.push({ say, rows: is, seen, pitch: now.pitch, ask, by: decides[ask] ?? (ask === 'Which values cross?' ? path[0] : 'desk'), of, rule, packet, ...(way[0] === '+' ? { in: path[0] } : { go: path }), lit: path,
      marked: Object.entries(is).flatMap(([b, all]) => Object.entries(all).filter(([k, t]) => was[b][k] !== t).map(([k]) => `${b}.${k}`)) });
  }
  return { name, steps: out };
};
