# Three walkthroughs

Write three walkthroughs of algorithms, each a program for Iron, a canvas app. A walkthrough shows the algorithm at work on one page of 1160 × 620, and the person drags through it, forwards and back.

**Read only the folder you were given** (its `docs.md`, which says all there is about writing a program), and use `/tmp/council59/eighteen/check.ts`. Look at nothing else in the repository or in `/tmp`, and write only in your own folder. Start no subagents. No web.

Each program is one file that stands by itself:

```js
defineModel(({ at }, ui) => {
  // the data, the algorithm, and what it writes down of each step
  // === PICTURE ===
  // everything else: layout, drawing, colours, motion, words that are placed
  return { outputs: { last, state }, scene };
});
```

- `at` is an input signal from 0 to `last`: how far along it is. 2.5 is halfway between step 2 and step 3. The picture depends on `at` alone.
- `outputs.last` is the number of the last step; `outputs.state` a function that gives the data at the present step, as plain values.
- **Every step that matters is one step of the walkthrough:** each comparison, each change of a link or a value, each special case.
- **Between two steps things move.** What is in both goes smoothly from place to place, what comes and goes fades. Nothing jumps.
- **Colour says what part a thing has now** (looked at, chosen, changed, finished), and a line of words says what happens, with the values in it.
- Clear, calm and legible, for somebody who learns the algorithm. No controls: the page has them.

The three:

1. `rbtree.js`: **insertion into a red-black tree**, of 7, 3, 18, 10, 22, 8, 11, 26, 2, 6, 13 in that order. The descent, the new node, each recolouring and each rotation.
2. `hashtable.js`: **a hash table with chaining that grows.** Four buckets at first, twice as many when more than 3 in 4 are filled (count / buckets > 0.75). Put these words with their lengths as values: pear, fig, apple, plum, kiwi, lime, grape, date, melon, then get kiwi and get mango (which is not there). Hash: the sum of the character codes, modulo the number of buckets. Growing moves every entry to its new bucket, one at a time.
3. `lru.js`: **a cache of the least recently used,** with a map from key to node and a doubly linked list, room for 4. Do: put A 1, put B 2, put C 3, put D 4, get B, put E 5, get A (gone), put C 9, put F 6, get D. Show the map, the list with its links, and what each call gives back.

Check each with `bun /tmp/council59/eighteen/check.ts YOUR_FILE.js`, and look at pictures of it with `--picture 3.4` (it writes a PNG beside the file). Look at several positions, between steps too, and mend what is wrong.

Your last message: for each file how many steps it has, and in two or three sentences what was most work and what you had to manage by hand.
