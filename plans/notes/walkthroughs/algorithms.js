// 1-linear
const A = [7, 2, 11, 8, 6, 3, 9, 5], want = 9;
for (let i = 0; i < A.length; i++) if (A[i] === want) break;
// 2-quicksort
const A = [7, 2, 11, 8, 6, 3, 12, 5, 9, 1], n = A.length;
const swap = (a, b) => { [A[a], A[b]] = [A[b], A[a]]; };
const sort = (lo, hi) => {
  if (lo >= hi) return;
  const pivot = A[hi];
  let i = lo;
  for (let j = lo; j < hi; j++) if (A[j] <= pivot) swap(i++, j);
  swap(i, hi);
  sort(lo, i - 1);
  sort(i + 1, hi);
};
sort(0, n - 1);
// 3-heapsort
const A = [4, 10, 3, 5, 1, 8, 7, 9], n = A.length;
let size = n;
const swap = (a, b) => { [A[a], A[b]] = [A[b], A[a]]; };
const sift = (i) => {
  for (;;) {
    const l = 2 * i + 1, r = l + 1;
    if (l >= size) return;
    const c = r < size && A[r] > A[l] ? r : l;
    if (A[c] <= A[i]) return;
    swap(i, c);
    i = c;
  }
};
for (let i = (n >> 1) - 1; i >= 0; i--) sift(i);
while (size > 1) { swap(0, --size); sift(0); }
// 4-dijkstra
const E = [['A', 'B', 4], ['A', 'C', 1], ['C', 'B', 2], ['B', 'D', 5], ['C', 'D', 8], ['C', 'F', 10], ['B', 'E', 9], ['D', 'E', 2], ['D', 'F', 3], ['E', 'G', 4], ['F', 'G', 1]];
const dist = { A: 0 }, from = {}, done = [], queue = ['A'];
while (queue.length) {
  const here = queue.shift();
  done.push(here);
  for (const [a, b, w] of E) {
    const to = a === here ? b : b === here ? a : null;
    if (!to || done.includes(to)) continue;
    const d = dist[here] + w;
    if (d < (dist[to] ?? Infinity)) { dist[to] = d; from[to] = here; if (!queue.includes(to)) queue.push(to); queue.sort((p, q) => dist[p] - dist[q]); }
  }
}
