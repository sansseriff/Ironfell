import { join, steps, trace } from 'std:motion';

defineModel(({ at }, ui) => {
  const ROOM = 4, CALLS = [['put', 'A', 1], ['put', 'B', 2], ['put', 'C', 3], ['put', 'D', 4], ['get', 'B'], ['put', 'E', 5], ['get', 'A'], ['put', 'C', 9], ['put', 'F', 6], ['get', 'D']];
  // The list runs from head to tail, two nodes that are always there; a node is named by its key.
  const nodes = { head: { prev: null, next: 'tail' }, tail: { prev: 'head', next: null } }, map = {};
  // For the picture: who stands in which place of the row and of the map, and who is lifted out of the row.
  const seats = { row: [], map: Array(ROOM).fill(null), lifted: null }, results = [];
  const say = trace({ nodes, map, seats, results });

  say(`An empty cache with room for ${ROOM}. The list holds only its two ends.`);
  CALLS.forEach(([op, key, value], call) => {
    const tell = (note, more) => say(note, { call, ...more });
    const link = (from, way, to, why = '', more) => { nodes[from][way] = to; tell(`${from}.${way} = ${to}.${why && ' ' + why}`, { ...more, changed: way + '-' + from }); };
    const unlink = (k, part) => {
      const { prev, next } = nodes[k];
      seats.row[seats.row.indexOf(k)] = null; seats.lifted = { key: k, front: false };
      link(prev, 'next', next, `Take ${k} out of the list: the link from the left goes past it.`, { [part]: k });
      link(next, 'prev', prev, `And so does the link from the right.`, { [part]: k });
    };
    const toFront = (k) => {
      const first = nodes.head.next;
      seats.lifted = { key: k, front: true };
      link(k, 'prev', 'head', `${k} goes to the front, right after head.`, { used: k });
      link(k, 'next', first, `After ${k} comes ${first === 'tail' ? 'the tail' : `${first}, first until now`}.`, { used: k });
      link(first, 'prev', k, `${first} points back to ${k}.`, { used: k });
      seats.row = [k, ...seats.row.filter((x) => x !== null)]; seats.lifted = null;
      link('head', 'next', k, `${k} is in the list, as the one used most recently.`, { used: k });
    };
    const back = (r, note, more) => { results[call] = r; tell(note, more); };

    const asked = `${op} ${key}${op === 'put' ? ` ${value}` : ''}`;
    if (key in map) {
      tell(`${asked}: look up ${key} in the map. It is there, and leads straight to its node.`, { used: key, looked: key });
      if (op === 'put') { const old = nodes[key].value; nodes[key].value = value; tell(`The value of ${key} changes from ${old} to ${value}.`, { used: key }); }
      unlink(key, 'used'); toFront(key);
      if (op === 'get') back(String(nodes[key].value), `get ${key} gives back ${nodes[key].value}.`, { used: key });
      else back('done', `put ${key} ${value} is done. It gives nothing back.`);
      return;
    }
    tell(`${asked}: look up ${key} in the map. It is not there.`);
    if (op === 'get') { back('not there', `get ${key} gives back nothing${CALLS.slice(0, call).some((c) => c[1] === key) ? `: ${key} was dropped to make room` : ''}. The list stays as it is.`); return; }
    if (Object.keys(map).length === ROOM) {
      const old = nodes.tail.prev;
      tell(`The cache is full: ${ROOM} of ${ROOM}. The one before tail, ${old}, has gone unused the longest: it must go.`, { dropped: old });
      unlink(old, 'dropped');
      delete map[old]; delete nodes[old]; seats.map[seats.map.indexOf(old)] = null; seats.lifted = null;
      tell(`${old} goes from the map too, and is gone.`);
    }
    nodes[key] = { value, prev: null, next: null }; seats.lifted = { key, front: true };
    tell(`A new node for ${key}, with the value ${value}.`, { used: key });
    map[key] = key; seats.map[seats.map.indexOf(null)] = key;
    tell(`The map leads from ${key} to its node.`, { used: key, looked: key });
    toFront(key);
    back('done', `put ${key} ${value} is done. It gives nothing back.`);
  });
  say(`Done. From the most recently used to the longest unused: ${seats.row.join(', ')}.`);

  // === PICTURE ===
  const last = say.states.length - 1, seat = (i) => 340 + i * 170, MAP = 510;
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content: String(content), textAnchor: 'middle', dominantBaseline: 'middle', fill: '#ffffff', fontSize: 14, ...props });
  const box = (key, x, y, width, height, fill, props) => ui.rect({ key, x: x - width / 2, y: y - height / 2, width, height, rx: 6, fill, ...props });
  const side = (key, x, y, content, textAnchor = 'start') => text(key, x, y, content, { textAnchor, fill: '@ink-2' });
  const draw = (s, k) => {
    const { row, lifted } = s.seats, place = { head: [90, 325], tail: [1070, 325] };
    row.forEach((key, i) => { if (key) place[key] = [seat(i), 325]; });
    if (lifted) place[lifted.key] = [lifted.front ? 207 : seat(row.indexOf(null)), 205];
    const link = (from, way, to) => { const now = s.changed === `${way}-${from}`; return to && place[to] && join(from, to, { name: way, arrow: true, side: 13, stroke: now ? '#16a34a' : '@muted', strokeWidth: now ? 4 : 2 }); };
    return [
      text('note', 40, 100, s.note, { textAnchor: 'start', fontSize: 19, fill: '@ink' }),
      CALLS.map(([op, key, value], i) => { const x = 90 + i * 108.8; return [
        box('call' + i, x, 32, 100, 26, s.call === i ? '#0369a1' : s.call > i || k === last ? '#475569' : '#718096'), text('words' + i, x, 32, `${op} ${key} ${value ?? ''}`),
        s.results[i] !== undefined && text('result' + i, x, 58, s.results[i] === 'done' ? '–' : '→ ' + s.results[i], { fill: '@ink', fontWeight: 600 }),
      ]; }),
      s.seats.map.map((key) => key && join('cell ' + key, key, { name: 'map', arrow: true, stroke: s.looked === key ? '#0369a1' : '@axis', strokeWidth: s.looked === key ? 3 : 2 })),
      Object.keys(s.nodes).map((key) => [link(key, 'next', s.nodes[key].next), link(key, 'prev', s.nodes[key].prev)]),
      s.seats.map.map((key, i) => [box('free' + i, seat(i), MAP, 100, 40, '@grid'), key && [box('cell ' + key, seat(i), MAP, 100, 40, s.looked === key ? '#0369a1' : '#475569'), text('cell of ' + key, seat(i), MAP, key, { fontSize: 17 })]]),
      Object.entries(s.nodes).map(([key, { value }]) => {
        const [x, y] = place[key], end = value === undefined;
        return [box(key, x, y, end ? 70 : 100, 56, end ? '#718096' : s.used === key ? '#0369a1' : s.dropped === key ? '#c2410c' : '#475569'), text('entry ' + key, x, y, end ? key : `${key}   ${value}`, { fontSize: end ? 15 : 19 })];
      }),
    ];
  };
  const scene = [
    side('newest', 55, 372, 'used most recently'), side('oldest', 1105, 372, 'unused for longest', 'end'), side('map', 55, MAP - 10, 'Map'), side('of map', 55, MAP + 10, 'from key to node'),
    side('legend', 55, 595, 'Upper arrows: next.   Lower arrows: prev.   Green: the link that changes in this step.'),
    steps(ui, say.states, at, draw),
  ];
  return { outputs: { last, state: () => say.at(at()) }, scene };
});
