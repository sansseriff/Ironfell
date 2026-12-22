//! Growing the wasm heap ahead of work whose size is known. The allocator
//! grows it 64 KB at a time, and each `memory.grow` on a large heap costs up
//! to milliseconds: 4.7 s of a 7 s import of a 50,000-shape drawing.

/// Make room for about `bytes` more. The block is freed at once and stays
/// with the allocator. When memory is short, allocation grows as usual.
pub fn reserve(bytes: usize) {
    let mut block = Vec::<u8>::new();
    let _ = std::hint::black_box(&mut block).try_reserve_exact(bytes);
    std::hint::black_box(&block);
}
