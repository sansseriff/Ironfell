import { join, steps, trace } from 'std:motion';

defineModel(({ at }, ui) => {
  const VALUES = [7, 3, 18, 10, 22, 8, 11, 26, 2, 6, 13];
  // Nodes by their value; left, right and parent are values too.
  const tree = { root: null, nodes: {} };
  const say = trace({ tree });
  const N = (v) => tree.nodes[v], red = (v) => v !== null && N(v).red;

  const put = (above, old, v) => {
    if (above === null) tree.root = v; else N(above)[N(above).left === old ? 'left' : 'right'] = v;
    if (v !== null) N(v).parent = above;
  };
  // side: where x goes down to. Its child on the other side comes up in its place.
  const rotate = (x, side) => {
    const other = side === 'left' ? 'right' : 'left', y = N(x)[other], inner = N(y)[side];
    put(N(x).parent, x, y);
    N(x)[other] = inner; if (inner !== null) N(inner).parent = x;
    N(y)[side] = x; N(x).parent = y;
    return inner;
  };

  say('An empty tree. The values in the queue go in one after another.', { next: 0 });
  VALUES.forEach((v, i) => {
    const next = i + 1;
    let above = null, here = tree.root;
    while (here !== null) {
      const side = v < here ? 'left' : 'right', child = N(here)[side];
      say(`Insert ${v}: ${v} is ${v < here ? 'less' : 'more'} than ${here}, so it goes ${side}${child === null ? `. Nothing is there: that is its place.` : `, on to ${child}.`}`, { next, held: { v, by: here, side }, parts: { compared: here } });
      above = here; here = child;
    }
    tree.nodes[v] = { red: true, left: null, right: null, parent: above };
    if (above === null) tree.root = v; else N(above)[v < above ? 'left' : 'right'] = v;
    say(above === null ? `${v} is the first value: it becomes the root. A new node is red.` : `${v} becomes the ${v < above ? 'left' : 'right'} child of ${above}. A new node is red.`, { next, parts: { node: v } });

    let z = v;
    while (red(N(z).parent)) {
      let p = N(z).parent; const g = N(p).parent, side = N(g).left === p ? 'left' : 'right', other = side === 'left' ? 'right' : 'left', u = N(g)[other];
      const parts = () => ({ node: z, parent: p, grandparent: g, ...(u !== null && { uncle: u }) });
      if (red(u)) {
        say(`${z} and its parent ${p} are both red, which may not be. The uncle ${u} is red too: recolour.`, { next, parts: parts() });
        N(p).red = false; say(`The parent ${p} turns black.`, { next, parts: parts() });
        N(u).red = false; say(`The uncle ${u} turns black.`, { next, parts: parts() });
        N(g).red = true; say(`The grandparent ${g} turns red, so that every path has as many black nodes as before.`, { next, parts: parts() });
        z = g;
        if (N(z).parent !== null && !red(N(z).parent)) say(`Go on from ${z}: its parent ${N(z).parent} is black, so all is well.`, { next, parts: { node: z, parent: N(z).parent } });
        continue;
      }
      const uncle = u === null ? 'there is no uncle, which counts as black' : `the uncle ${u} is black`;
      if (N(p)[other] === z) {
        say(`${z} and its parent ${p} are both red; ${uncle}. ${g}, ${p}, ${z} make a bend: straighten it first.`, { next, parts: parts() });
        rotate(p, side);
        [z, p] = [p, z];
        say(`Rotate ${z} to the ${side}: ${p} comes up, ${z} goes down${N(z)[other] === null ? '' : ` and takes over ${N(z)[other]}`}. Now ${g}, ${p}, ${z} are in line.`, { next, parts: parts() });
      } else say(`${z} and its parent ${p} are both red; ${uncle}. ${g}, ${p}, ${z} are in line: recolour, then rotate.`, { next, parts: parts() });
      N(p).red = false; say(`The parent ${p} turns black.`, { next, parts: parts() });
      N(g).red = true; say(`The grandparent ${g} turns red.`, { next, parts: parts() });
      const inner = rotate(g, other);
      say(`Rotate ${g} to the ${other}: ${p} comes up, ${g} goes down${inner === null ? '' : ` and takes over ${inner}`}. No red node has a red child now.`, { next, parts: { node: z, parent: p } });
    }
    if (red(tree.root)) {
      N(tree.root).red = false;
      say(`The root is always black: ${tree.root} turns black.`, { next, parts: { node: tree.root } });
    } else if (z === v && N(v).parent === above && !red(above)) say(`Its parent ${above} is black: nothing to mend.`, { next, parts: { node: v, parent: above } });
  });
  say(`All ${VALUES.length} values are in. No path down is more than twice as long as another.`, { next: VALUES.length });

  // === PICTURE ===
  const last = say.states.length - 1, R = 22;
  const PARTS = { compared: '@series-2', new: '@series-1', node: '@series-1', parent: '@series-4', grandparent: '@series-3', uncle: '@series-6' };
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content: String(content), textAnchor: 'middle', dominantBaseline: 'middle', fill: '@ink-2', fontSize: 14, ...props });
  const draw = ({ tree: { root, nodes }, held, parts = {}, note }) => {
    // Each value has the column of its rank, so a rotation moves nodes only up and down.
    const all = [...Object.keys(nodes).map(Number), ...(held ? [held.v] : [])].sort((a, b) => a - b), place = {};
    const walk = (v, depth) => { if (v === null) return; place[v] = [580 + (all.indexOf(v) - (all.length - 1) / 2) * 94, 180 + depth * 87]; walk(nodes[v].left, depth + 1); walk(nodes[v].right, depth + 1); };
    walk(root, 0);
    // The new value goes down beside the nodes it is compared with, on the side it will take.
    const aside = held?.side === 'left' ? -1 : 1;
    if (held) place[held.v] = [place[held.by][0] + aside * 30, place[held.by][1] - 45];
    const part = (v) => (held?.v === v ? 'new' : Object.keys(parts).find((name) => parts[name] === v));
    return [
      text('note', 40, 84, note, { textAnchor: 'start', fontSize: 19, fill: '@ink' }),
      all.map((v) => nodes[v] && nodes[v].parent !== null && join('node' + nodes[v].parent, 'node' + v)),
      [...VALUES].sort((a, b) => (a === held?.v) - (b === held?.v)).map((v) => {
        const waits = !place[v], [cx, cy] = place[v] ?? [690 + VALUES.indexOf(v) * 41, 36], has = part(v);
        return [
          has && ui.circle({ key: 'ring' + v, cx, cy, r: R + 5, fill: 'none', stroke: PARTS[has], strokeWidth: 4 }),
          ui.circle({ key: 'node' + v, cx, cy, r: waits ? 15 : R, fill: waits ? '@series-8' : nodes[v]?.red === false ? '#1e293b' : '#dc2626' }),
          text('value' + v, cx, cy, v, { fontSize: waits ? 13 : 17, fontWeight: 600, fill: '#ffffff' }),
          has && text('part' + v, has === 'new' ? cx + aside * 46 : cx, has === 'new' ? cy : cy + 38, has === 'node' ? 'this node' : has, { fill: PARTS[has], fontSize: 13 }),
        ];
      }),
    ];
  };
  const scene = [
    text('title', 40, 36, 'Insertion into a red-black tree', { textAnchor: 'start', fontSize: 16 }), text('queue', 660, 36, 'Queue', { textAnchor: 'end' }),
    text('rules', 40, 598, 'The root is black.   No red node has a red child.   Every path down has as many black nodes.', { textAnchor: 'start' }),
    steps(ui, say.states, at, draw),
  ];
  return { outputs: { last, state: () => say.at(at()) }, scene };
});
