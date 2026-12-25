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

/// What is allocated now, for `soak.mjs`: the heap itself never shrinks, so
/// its size hides a leak until it is large. Only in a build made to count.
#[cfg(all(feature = "count-heap", target_arch = "wasm32"))]
mod count {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    /// Blocks and bytes in use, by the power of two a block fits in.
    static BLOCKS: [AtomicUsize; 32] = [const { AtomicUsize::new(0) }; 32];
    static BYTES: [AtomicUsize; 32] = [const { AtomicUsize::new(0) }; 32];

    struct Counted;
    #[global_allocator]
    static ALLOCATOR: Counted = Counted;

    /// Of how many blocks one is told to the page with where it was asked for
    /// (`soak.mjs` with TRACE), to say what a leak is. None while 0.
    static TRACED: AtomicUsize = AtomicUsize::new(0);
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis)]
        fn __asked(at: usize, size: usize);
        #[wasm_bindgen(js_namespace = globalThis)]
        fn __freed(at: usize);
    }
    fn traced(at: *mut u8) -> bool {
        let one_in = TRACED.load(Relaxed);
        one_in > 0 && (at as usize / 16).wrapping_mul(0x9e37_79b1) % one_in == 0
    }
    #[unsafe(no_mangle)]
    extern "C" fn heap_trace(one_in: usize) {
        TRACED.store(one_in, Relaxed);
    }

    fn class(size: usize) -> usize {
        size.next_power_of_two().trailing_zeros().min(31) as usize
    }
    // SAFETY: `System` does the work, and is given what it gave.
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            BLOCKS[class(l.size())].fetch_add(1, Relaxed);
            BYTES[class(l.size())].fetch_add(l.size(), Relaxed);
            let p = unsafe { System.alloc(l) };
            if traced(p) {
                __asked(p as usize, l.size());
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            BLOCKS[class(l.size())].fetch_sub(1, Relaxed);
            BYTES[class(l.size())].fetch_sub(l.size(), Relaxed);
            if traced(p) {
                __freed(p as usize);
            }
            unsafe { System.dealloc(p, l) }
        }
    }
    #[unsafe(no_mangle)]
    extern "C" fn heap_blocks(class: usize) -> usize {
        BLOCKS[class].load(Relaxed)
    }
    #[unsafe(no_mangle)]
    extern "C" fn heap_bytes(class: usize) -> usize {
        BYTES[class].load(Relaxed)
    }
}
