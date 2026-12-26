//! Buffers of triangles used again. A drag changes a few dozen meshes a frame,
//! and making a buffer costs more than filling one.
use std::sync::{Arc, Mutex, Weak};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device};

/// Turns a buffer waits for a use before it is let go.
const IDLE: u64 = 120;
/// The most that wait for the next turn.
const BACK: usize = 4096;

#[derive(Clone, Default)]
pub(crate) struct Pool(Arc<Mutex<Shelf>>);
#[derive(Default)]
struct Shelf {
    turn: u64,
    /// By size, a power of two: the buffer, and when it came back.
    free: Vec<Vec<(Buffer, u64)>>,
    /// Given back, perhaps after a draw that has not been submitted.
    back: Vec<Buffer>,
}

/// A buffer with room for vertices and indices, given back when its last copy
/// is dropped.
#[derive(Clone)]
pub(crate) struct Lent(Arc<Loan>);
struct Loan {
    buffer: Buffer,
    from: Weak<Mutex<Shelf>>,
}
impl Drop for Loan {
    fn drop(&mut self) {
        if let Some(shelf) = self.from.upgrade()
            && let Ok(mut shelf) = shelf.lock()
            && shelf.back.len() < BACK
        {
            shelf.back.push(self.buffer.clone());
        }
    }
}
impl std::ops::Deref for Lent {
    type Target = Buffer;
    fn deref(&self) -> &Buffer {
        &self.0.buffer
    }
}
impl PartialEq for Lent {
    /// The same buffer still holding the same.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl From<Buffer> for Lent {
    fn from(buffer: Buffer) -> Self {
        Self(Arc::new(Loan { buffer, from: Weak::new() }))
    }
}

impl Pool {
    pub const USES: BufferUsages = BufferUsages::VERTEX.union(BufferUsages::INDEX).union(BufferUsages::COPY_DST);

    /// Call once everything encoded so far has been submitted: a write lands
    /// before all that is submitted after it.
    pub fn turn(&self) {
        let mut shelf = self.0.lock().unwrap();
        shelf.turn += 1;
        let turn = shelf.turn;
        for buffer in std::mem::take(&mut shelf.back) {
            let class = buffer.size().trailing_zeros() as usize;
            if shelf.free.len() <= class {
                shelf.free.resize_with(class + 1, Vec::new);
            }
            shelf.free[class].push((buffer, turn));
        }
        // The last back is the first used, so the idle are at the front.
        for free in &mut shelf.free {
            let idle = free.partition_point(|(_, at)| at + IDLE < turn);
            // Dropped, a browser would keep it until it collects garbage.
            free.drain(..idle).for_each(|(buffer, _)| buffer.destroy());
        }
    }
    /// A buffer of at least `size` bytes, holding anything.
    pub fn take(&self, d: &Device, size: u64) -> Lent {
        let size = size.next_power_of_two().max(256);
        let free = self.0.lock().unwrap().free.get_mut(size.trailing_zeros() as usize).and_then(Vec::pop);
        let buffer = free.map(|f| f.0).unwrap_or_else(|| {
            d.create_buffer(&BufferDescriptor { label: Some("Iron triangles"), size, usage: Self::USES, mapped_at_creation: false })
        });
        Lent(Arc::new(Loan { buffer, from: Arc::downgrade(&self.0) }))
    }
}
