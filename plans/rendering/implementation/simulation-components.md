# Trusted simulation components

20 December 2026 · Optional experiment after the [typed producer](../research/simulation.md).
The component exposes ordinary typed ports, contexts and slots. A JS or Wasm
kernel owns dense state. It publishes packed output and named scalar summaries
for one accepted step. Preserve stable row keys only where selection requires them.

1. Start with a transferable typed buffer. Specify layout version, generation,
   sequence, stride, capacity, count and units. Check bounds, alignment and
   stale results before publication. Reset on document or kernel replacement.
2. Compare against a dedicated shared WebAssembly.Memory under cross-origin
   isolation. Give a trusted worker two output slots with atomic ownership
   transitions from free to writing to ready to reading to free. Never overwrite
   an active reader. Bound queue depth and define whether skipped visual frames
   may be dropped independently of simulation steps.
3. Test mismatched layouts, reset during write, stalled worker, missing isolation
   and a slow GPU consumer. Compare checksums, copies, latency and peak bytes
   through upload. Keep transfers unless sharing wins on representative data.

Offsets do not isolate a module given the whole memory. Keep Iron's document
heap private. A future whole-heap trial requires fully trusted modules, compatible
allocators and a growth protocol. Browser component-model support is optional.
Shared CPU memory still incurs GPU upload. Simulation steps stay outside undo
history. Freeze a snapshot through one document transaction.
