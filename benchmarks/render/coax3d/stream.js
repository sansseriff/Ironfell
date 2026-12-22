// Same worker as the live editor. Keep XY in JS and issue one WebGPU copy
// per accepted batch. No particle travels through the document command API.
export function makeStream(device, buffer, count) {
  const xy = new Float32Array(count * 2);
  // Exact positions for free particles reflecting off a rectangular box.
  // Time is the accepted revision, so a new reader never integrates old steps.
  const reflect = (x) => Math.abs((x % 2) - 1);
  return (revision) => {
    for (let i = 0; i < count; i++) {
      const x = (i % 101) / 101 + revision * (1 + (i % 7)) / 900;
      const y = (i % 103) / 103 + revision * (1 + (i % 11)) / 260;
      xy[2 * i] = 1.6 * reflect(x) - 0.8;
      xy[2 * i + 1] = 0.35 + 0.4 * reflect(y);
    }
    device.queue.writeBuffer(buffer, 0, xy);
  };
}
