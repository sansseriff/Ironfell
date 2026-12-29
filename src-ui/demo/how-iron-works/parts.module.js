// What Iron is made of, where that lives, and nine things that happen in it. Data only: `story` works out what holds at each step,
// `diagram` draws it.
//   A block holds rows, by name. A step goes along links (`go`, block after block, with a `packet`) or stays `in` one. It `change`s rows: to
//   a text, or to [what it says while this step is the present one, what it says after]. A flow may begin where another ended (`after`).

export const blocks = [
  { id: 'interface', name: 'Interface', line: 'Panels, inspector, menus (Svelte)', about: 'Plain HTML around the canvas. It sends commands, and is told what changed. It never draws the scene.' },
  { id: 'agent', name: 'Agent', line: 'Scripts that edit through the SDK', about: 'One script reads, edits and checks in one go. Each commit in it is one transaction, and one step of undo.' },
  { id: 'document', name: 'Document', line: 'What is written down, and undo', holds: { k: 'k = 3', w: 'box.w = {40 · k}', undo: 'undo: 12 steps' },
    about: 'Only edits change it, each a transaction. A formula is written down, its result is not.' },
  { id: 'graph', name: 'Graph', line: 'Signals: who reads whom', holds: { k: 'k 3', w: 'box.w 120', v: 'A.v → handle', x: 'label.x 172' },
    about: 'Each cell knows its readers by number. A change goes straight to them, lowest first, each once; a value that comes out the same wakes nobody. Nothing is scanned or compared.' },
  { id: 'picture', name: 'Picture', line: 'The 2D page as drawing orders, in order', holds: { box: 'box: rect 120×40', label: 'label: text', dot: 'dot: circle' },
    about: 'One entry per shape. Only the entry of a shape that changed is made again.' },
  { id: 'scene', name: '3D scene', line: 'Meshes and where they stand', holds: { lens: 'lens: 28 numbers', camera: 'camera: 20 numbers' },
    about: 'A mesh’s triangles are made once. 28 numbers say where it stands, where it is cut and how it looks; a camera is 20.' },
  { id: 'a', name: 'Program A', line: 'A signal graph of its own: v = big list from k', holds: { k: 'k 3', v: 'v 100,000 numbers' },
    about: 'Set up once. After that only what reads a changed input runs.' },
  { id: 'b', name: 'Program B', line: 'Draws one dot from A.v', holds: { x: 'dot.cx 172' }, about: 'It reads A’s list where it is: the list never crosses.' },
  { id: 'feed', name: 'Feed', line: 'A simulation that never waits', holds: { frame: 'frame 318' },
    about: 'Asked for one frame at a time; the engine takes the newest at the start of a tick. Not in a file, not undone.' },
  { id: 'flat', name: '2D buffers', line: 'Triangles and places of the shapes', holds: { box: 'box ▦', label: 'label ▦', dot: 'dot ▦' },
    about: 'Kept from frame to frame. A changed shape overwrites its own bytes.' },
  { id: 'solid', name: '3D buffers', line: 'Triangles, objects, cameras', holds: { triangles: 'lens triangles', place: 'lens place', camera: 'camera' },
    about: 'Kept too. Turning the camera writes 80 bytes at most, and no triangle.' },
  { id: 'canvas', name: 'Canvas', line: 'One picture for all panels', about: 'Each panel keeps the picture of its page; only one in which something changed is drawn again.' },
  { id: 'disk', name: 'Disk', line: 'Saved documents', holds: { file: 'main: snapshot + log' }, about: 'The page writes down each transaction after it is made, never during a drag.' },
];

/** [from, to]; 'both': things go either way. */
export const links = [
  ['interface', 'document'], ['agent', 'document'], ['document', 'graph'], ['graph', 'picture'], ['graph', 'scene'], ['picture', 'flat'], ['scene', 'solid'],
  ['flat', 'canvas'], ['solid', 'canvas'], ['graph', 'a', 'both'], ['graph', 'b', 'both'], ['feed', 'graph', 'both'], ['interface', 'graph'], ['graph', 'agent'], ['document', 'disk'], ['canvas', 'interface'],
];

/** Where it all is, in px. A lane: [x, y, width, height]. A block: [x, y, width]; it is as high as what it holds. */
export const places = {
  web: {
    name: 'Web',
    lanes: [
      { id: 'one', name: 'Page', line: 'thread 1: the browser’s main thread', box: [60, 68, 240, 276], head: 260 },
      { id: 'two', name: 'Engine', line: 'thread 2: a worker, Rust compiled to wasm', box: [450, 68, 640, 482] },
      { id: 'three', name: 'Programs', line: 'thread 3: a worker, JavaScript', box: [1250, 68, 310, 388], foot: 'Between it and the engine: 16 MB of shared memory, on which the engine sleeps (Atomics.wait). Where a page may not share, messages.' },
      { id: 'beside', name: 'Feeds', line: 'a worker for each', box: [1250, 484, 310, 160] },
      { id: 'gpu', name: 'GPU', line: 'WebGPU, one canvas handed to the engine’s worker', box: [60, 582, 1030, 178], head: 214 },
      { id: 'disk', name: 'Disk', line: 'the browser’s private files (OPFS), written by the page', box: [60, 372, 240, 180] },
    ],
    at: { interface: [74, 118, 212], agent: [74, 240, 212], document: [464, 118, 240], graph: [836, 118, 240], picture: [464, 376, 240], scene: [836, 376, 240],
      a: [1264, 118, 282], b: [1264, 282, 282], feed: [1264, 534, 282], canvas: [74, 672, 212], flat: [464, 600, 240], solid: [836, 600, 240], disk: [74, 442, 212] },
  },
  native: {
    name: 'Native (macOS)',
    lanes: [
      { id: 'one', name: 'Web view', line: 'thread 1: a transparent WKWebView over the window', box: [430, 68, 626, 148] },
      { id: 'two', name: 'Engine', line: 'thread 2: the app’s main thread, Rust, started by each frame of the display', box: [430, 262, 626, 484], head: 290 },
      { id: 'three', name: 'Programs', line: 'thread 3: its own, JavaScript in JavaScriptCore', box: [60, 262, 260, 414], foot: 'Between it and the engine: a desk behind a lock. The engine sleeps on a condition variable.' },
      { id: 'beside', name: 'Feeds', line: 'none yet', box: [60, 68, 260, 160] },
      { id: 'gpu', name: 'GPU', line: 'Metal (through wgpu), one layer under the web view', box: [1160, 262, 420, 444], head: 260 },
      { id: 'disk', name: 'Disk', line: 'the same, in the web view', box: [1160, 68, 240, 158] },
    ],
    at: { interface: [444, 118, 232], agent: [810, 118, 232], document: [444, 330, 220], graph: [444, 538, 220], picture: [856, 330, 186], scene: [856, 570, 186],
      a: [74, 330, 232], b: [74, 496, 232], feed: [74, 118, 232], canvas: [1426, 580, 140], flat: [1174, 330, 182], solid: [1174, 530, 182], disk: [1174, 118, 212] },
    missing: ['feed'],
  },
};

export const flows = [
  { id: 'drag', name: 'A slider is dragged', kind: 'a preview', lead: 'A slider stands for k. The box is 40 · k wide.', steps: [
    { go: ['interface', 'graph'], packet: 'pointer', change: { graph: { k: ['k 3 → 4', 'k 4'] } }, say: 'The hand is on the slider. The new value goes over the old one in the graph. The document is not touched.' },
    { in: 'graph', change: { graph: { w: ['box.w 120 → 160', 'box.w 160'] } }, say: 'box.w reads k, so it runs. label and all other cells are not even asked.' },
    { go: ['graph', 'picture'], packet: 'box.w', change: { picture: { box: 'box: rect 160×40' } }, say: 'One shape’s entry is made again.' },
    { go: ['picture', 'flat'], packet: 'box, some bytes', change: { flat: { box: 'box ▦' } }, say: 'And its bytes are overwritten.' },
    { go: ['flat', 'canvas'], say: 'The panel is drawn. All of it in the frame in which the hand moved.' },
  ] },
  { id: 'commit', name: 'The slider is let go', kind: 'a commit', after: 'drag', lead: 'The hand has moved k to 4, and nothing of that is written down yet.', steps: [
    { go: ['interface', 'document'], packet: 'k = 4', change: { document: { k: ['k = 3 → 4', 'k = 4'], undo: 'undo: 13 steps' } }, say: 'Now it is written down, as one transaction, however long the drag was.' },
    { go: ['document', 'graph'], say: 'The preview is taken off before the value is written, so box.w runs twice: back to 120, and to 160 again. No frame is drawn between.' },
    { go: ['document', 'disk'], packet: 'the transaction', change: { disk: { file: 'main: snapshot + log' } }, say: 'And saved.' },
  ] },
  { id: 'programs', name: 'Programs answer', kind: 'the edge between Rust and JavaScript', lead: 'The same drag once more, now with the two programs that hang on k.', steps: [
    { in: 'graph', change: { graph: { k: ['k 3 → 4', 'k 4'], w: ['box.w 120 → 160', 'box.w 160'] } }, say: 'box.w follows k as before. Program A reads k too, but cannot run here: the graph notes that it has work, and settles everything else first.' },
    { go: ['graph', 'a'], packet: 'batch 7: k = 4', say: 'All programs that have work and wait for no other go as one batch. Only the inputs that changed are in it.' },
    { in: 'a', change: { a: { k: 'k 4', v: 'v 100,000 numbers' } }, say: 'Its own signals run what reads k.' },
    { go: ['a', 'graph'], packet: 'v: another one', change: { graph: { v: 'A.v → handle (2nd)' } }, say: 'The engine has slept meanwhile, for 8 ms at most. The answer says that v is another, and not what is in it: the list stays.' },
    { go: ['graph', 'b'], packet: 'batch 8: v = A’s 2nd', say: 'B reads A.v, so it goes next, never on a mix of old and new.' },
    { in: 'b', change: { b: { x: ['dot.cx 172 → 229', 'dot.cx 229'] } }, say: 'It reads the list in place.' },
    { go: ['b', 'graph'], packet: 'dot.cx = 229', say: 'One number of one shape comes back.' },
    { go: ['graph', 'picture'], packet: 'box.w and dot', change: { picture: { box: 'box: rect 160×40', dot: 'dot: circle' } }, say: 'Only now is the picture brought up to date, with the box and the dot together.' },
    { go: ['picture', 'flat', 'canvas'], packet: 'both, some bytes', change: { flat: { box: 'box ▦', dot: 'dot ▦' } }, say: 'Their bytes are overwritten, and the panel is drawn.' },
  ] },
  { id: 'slow', name: 'A program is slow', after: 'programs', lead: 'The hand moves on, to 5. This time Program A needs longer than a frame.', steps: [
    { go: ['graph', 'a'], packet: 'batch 9: k = 5', change: { graph: { k: ['k 4 → 5', 'k 5'], w: ['box.w 160 → 200', 'box.w 200'] }, a: { k: 'k 5' } }, say: 'The engine waits.' },
    { in: 'graph', tag: '8 ms', say: 'Then it goes on without, so the page never stands still.' },
    { go: ['graph', 'picture', 'flat', 'canvas'], packet: 'box.w', change: { picture: { box: 'box: rect 200×40' }, flat: { box: 'box ▦' } }, say: 'What Rust can work out itself is drawn in this frame. The dot is the old one. From the next frame on, Program A’s status says that it is pending.' },
    { go: ['a', 'graph'], packet: 'v: another one', change: { a: { v: 'v 100,000 numbers' }, graph: { v: 'A.v → handle (3rd)' } }, say: 'The answer comes when it comes, and is taken in at the next tick.' },
  ] },
  { id: 'feed', name: 'A feed streams', lead: 'A simulation of 100,000 points runs beside all this.', steps: [
    { go: ['graph', 'feed'], packet: 'gravity = 9.8', say: 'It is told its inputs, and asked for one frame.' },
    { in: 'feed', change: { feed: { frame: 'frame 319' } }, say: 'It works beside the engine. Nobody waits for it.' },
    { go: ['feed', 'graph'], packet: '800,000 bytes', say: 'The frame is packed into a buffer, which is handed to the engine’s thread without a copy. The engine copies it into its own memory at the start of its tick.' },
    { go: ['graph', 'picture', 'flat', 'canvas'], packet: '100,000 points', say: 'Drawn straight from the frame, with no program between.' },
  ], missing: { native: 'Not there yet: feeds run on the web only. In the app for macOS, one says so instead of streaming.' } },
  { id: 'camera', name: 'The camera turns', kind: '3D', lead: 'A 3D page with a lens stands in a 2D page, and a hand turns it.', steps: [
    { go: ['interface', 'graph'], packet: 'pointer', say: 'How it is turned belongs to the document here, so the graph has it as a preview. A 3D page in a panel of its own turns the panel’s view, and the graph is not asked.' },
    { go: ['graph', 'scene'], packet: 'camera', change: { scene: { camera: 'camera: 20 numbers' } }, say: 'Only the camera is another.' },
    { go: ['scene', 'solid'], packet: '80 bytes at most', change: { solid: { camera: 'camera' } }, say: 'No triangle goes to the GPU, and no mesh is made.' },
    { go: ['solid', 'canvas'], say: 'The same scene from another side.' },
  ] },
  { id: 'mesh', name: 'A mesh moves', kind: '3D', after: 'drag', lead: 'Where the lens stands hangs on k as well, and k has just changed.', steps: [
    { in: 'graph', change: { graph: { z: ['lens.z 1.5 → 2', 'lens.z 2'] } }, say: 'lens.z is a formula of k, so it runs.' },
    { go: ['graph', 'scene'], packet: 'lens.z', change: { scene: { lens: 'lens: 28 numbers' } }, say: 'Its place is another. Its triangles are not.' },
    { go: ['scene', 'solid'], packet: '48 bytes', change: { solid: { place: 'lens place' } }, say: 'The 12 numbers of its place are overwritten. If it throws a shadow, the shadows are drawn again.' },
    { go: ['solid', 'canvas'], say: 'The same lens in another place.' },
  ] },
  { id: 'edit', name: 'An agent edits', after: 'commit', lead: 'An agent has written a script, and runs it.', steps: [
    { go: ['agent', 'document'], packet: 'one transaction, 40 changes', change: { document: { undo: 'undo: 14 steps' } }, say: 'A script made them all at once, with formulas, shapes and programs in it.' },
    { go: ['document', 'graph'], say: 'Only what reads what was changed runs.' },
    { go: ['graph', 'a', 'graph'], packet: 'batch 10', say: 'The commit waits until the programs it touched have answered.' },
    { go: ['graph', 'agent'], packet: 'ready, 0 errors', say: 'So the script gets the outcome, and can check it at once.' },
  ] },
  { id: 'nothing', name: 'Nothing happens', lead: 'Nobody touches anything.', steps: [
    { say: 'No pointer, no clock, no feed: nothing runs, nothing is compared and no frame is drawn. The canvas keeps its picture.' },
  ] },
];
