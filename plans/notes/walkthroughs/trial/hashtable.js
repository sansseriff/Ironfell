import { join, steps, trace } from 'std:motion';

defineModel(({ at }, ui) => {
  const CALLS = [...['pear', 'fig', 'apple', 'plum', 'kiwi', 'lime', 'grape', 'date', 'melon'].map((key) => ['put', key, key.length]), ['get', 'kiwi'], ['get', 'mango']];
  const FULL = 0.75, empty = (n) => Array.from({ length: n }, () => []);
  // A table: buckets of chains of { key, value }. `bigger` is there while the table grows.
  const now = { table: { size: 4, buckets: empty(4) }, bigger: null, count: 0, results: [] };
  const say = trace(now);
  const sum = (key) => [...key].reduce((n, c) => n + c.charCodeAt(0), 0);

  say('An empty table of 4 buckets. Each bucket holds a chain of entries.');
  CALLS.forEach(([op, key, value], call) => {
    const h = sum(key), n = now.table.size, b = h % n, chain = now.table.buckets[b];
    const held = { key, value: value ?? '?' }, letters = [...key].map((c) => `${c} ${c.charCodeAt(0)}`).join(' + ') + ` = ${h}`;
    say(`${op} ${key}${op === 'put' ? ` ${value}` : ''}: its hash is the sum of its character codes, ${h}.`, { call, held, sum: letters });
    const hash = `${letters}   →   ${h} mod ${n} = ${b}`, on = { call, held, over: b, sum: hash };
    say(`${h} mod ${n} = ${b}: ${key} belongs in bucket ${b}, ${chain.length ? `where a chain of ${chain.length} hangs.` : 'which is empty.'}`, on);
    let found = null;
    for (const [i, e] of chain.entries()) {
      if (e.key === key) { found = e; say(`Is ${e.key} the key ${key}? Yes: found.`, { ...on, found: e.key }); break; }
      say(`Is ${e.key} the key ${key}? No: ${i + 1 < chain.length ? 'on to the next in the chain.' : 'and the chain ends here.'}`, { ...on, compared: e.key });
    }
    if (op === 'get') {
      now.results[call] = found ? String(found.value) : 'not there';
      say(found ? `get ${key} gives back ${found.value}.` : `The chain has no ${key}: get ${key} gives back nothing.`, { call, found: found?.key, sum: hash, over: b });
      return;
    }
    if (found) { found.value = value; say(`${key} has the value ${value} now.`, { call, found: key, sum: hash }); return; }
    chain.push({ key, value }); now.count++;
    say(`${key} goes ${chain.length === 1 ? `into bucket ${b}` : `to the end of the chain, after ${chain.at(-2).key}`}.`, { call, found: key, over: b, sum: hash });
    const load = now.count / n, much = load > FULL;
    say(`${now.count} ${now.count === 1 ? 'entry' : 'entries'} in ${n} buckets: ${now.count} / ${n} = ${+load.toFixed(3)}, ${much ? `more than ${FULL}. The table must grow.` : `not more than ${FULL}. It is large enough.`}`, { call, full: much });
    if (!much) return;
    now.bigger = { size: 2 * n, buckets: empty(2 * n) };
    say(`A new table with twice as many buckets: ${2 * n}. Each entry moves to it.`, { call });
    now.table.buckets.forEach((old, from) => {
      while (old.length) {
        const e = old.shift(), s = sum(e.key), to = s % (2 * n);
        now.bigger.buckets[to].push(e);
        say(`${e.key}: ${s} mod ${2 * n} = ${to}. It moves from the old bucket ${from} to the new bucket ${to}.`, { call, moved: e.key, over: to, sum: `${e.key} ${s}   →   ${s} mod ${2 * n} = ${to}` });
      }
    });
    now.table = now.bigger; now.bigger = null;
    say(`The old table is empty and goes. The new one takes its place: ${now.count} / ${2 * n} = ${+(now.count / 2 / n).toFixed(3)}.`, { call });
  });
  say(`Done: ${now.count} entries in ${now.table.size} buckets, and no chain longer than ${Math.max(...now.table.buckets.map((c) => c.length))}.`);

  // === PICTURE ===
  const last = say.states.length - 1, middle = (size, b) => 580 + (b - (size - 1) / 2) * 66;
  const text = (key, x, y, content, props) => ui.text({ key, x, y, content: String(content), textAnchor: 'middle', dominantBaseline: 'middle', fill: '#ffffff', fontSize: 14, ...props });
  const box = (key, x, y, width, height, fill, props) => ui.rect({ key, x: x - width / 2, y: y - height / 2, width, height, rx: 6, fill, ...props });
  const line = (key, y, content, props) => text(key, 40, y, content, { textAnchor: 'start', fontSize: 15, fill: '@ink-2', ...props });
  const entry = (key, value, x, y, fill = '#475569') => [box(key, x, y, 60, 38, fill), text('key ' + key, x, y - 8, key.trim(), { fontWeight: 600 }), text('value ' + key, x, y + 10, value, { fontSize: 13 })];
  const draw = (s, k) => {
    const table = (t, y, aim) => t?.buckets.map((chain, b) => {
      const x = middle(t.size, b), name = `bucket ${b} of ${t.size}`, on = aim && s.over === b;
      return [
        chain.map((e, i) => join(i ? chain[i - 1].key : name, e.key, { arrow: true })),
        box(name, x, y, 60, 28, '@grid', { stroke: on ? '#0369a1' : '@axis', strokeWidth: on ? 3 : 1 }), text('number ' + name, x, y, b, { fill: '@ink' }),
        chain.map((e, i) => entry(e.key, e.value, x, y + 51 + i * 54, s.compared === e.key ? '#ea580c' : s.found === e.key ? '#15803d' : s.moved === e.key ? '#7c3aed' : undefined)),
      ];
    });
    return [
      line('note', 90, s.note, { fontSize: 19, fill: '@ink' }), line('sum', 122, s.sum ?? ''),
      line('load', 122, `${s.count} / ${s.table.size} = ${+(s.count / s.table.size).toFixed(3)} full`, { x: 1120, textAnchor: 'end' }),
      CALLS.map(([op, key, value], i) => { const x = 66 + i * 102.8; return [
        box('call' + i, x, 32, 96, 26, s.call === i ? '#0369a1' : s.call > i || k === last ? '#475569' : '#718096'), text('words' + i, x, 32, `${op} ${key} ${value ?? ''}`, { fontSize: 13 }),
        s.results[i] !== undefined && text('result' + i, x, 57, '→ ' + s.results[i], { fill: '@ink', fontWeight: 600 }),
      ]; }),
      table(s.table, 226, !s.bigger), table(s.bigger, 438, true),
      // The entry in hand waits above its bucket. One that is only asked for is another than the one that is there.
      s.held && entry(s.held.value === '?' ? s.held.key + ' ' : s.held.key, s.held.value === '?' ? 'asked for' : s.held.value, s.over === undefined ? 580 : middle(s.table.size, s.over), 176, '#0369a1'),
    ];
  };
  return { outputs: { last, state: () => say.at(at()) }, scene: [steps(ui, say.states, at, draw)] };
});
