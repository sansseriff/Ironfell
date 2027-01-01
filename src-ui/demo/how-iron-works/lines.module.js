// lines of iron: a curve from one thing to another, [from, its handle, the other's handle, to]: the point part of the way along it, its path, and its arrow.
export const on = ([a, b, c, d], u) => [0, 1].map((i) => (1 - u) ** 3 * a[i] + 3 * (1 - u) ** 2 * u * b[i] + 3 * (1 - u) * u * u * c[i] + u ** 3 * d[i]);
export const path = ([a, b, c, d]) => `M${a}C${b} ${c} ${d}`;
export const head = ([, , c, d], n = 9) => { const t = Math.atan2(d[1] - c[1], d[0] - c[0]), q = (o) => `${d[0] - n * Math.cos(t + o)} ${d[1] - n * Math.sin(t + o)}`; return `M${d}L${q(0.42)}L${q(-0.42)}Z`; };
