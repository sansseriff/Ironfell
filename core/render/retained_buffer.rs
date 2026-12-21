//! One owner per independently submitted data set. Never share a slot between
//! draws whose writes can be queued before the same submission.
use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, Queue};

#[derive(Default)]
pub(crate) struct Words {
    buffer: Option<Buffer>,
    previous: Vec<f32>,
}

impl Words {
    pub fn allocate(
        &mut self,
        d: &Device,
        usage: BufferUsages,
        count: usize,
        label: &str,
    ) -> &Buffer {
        let size = count as u64 * 4;
        if self
            .buffer
            .as_ref()
            .is_none_or(|b| b.size() < size || !b.usage().contains(usage))
        {
            self.buffer = Some(d.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size.next_power_of_two(),
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.previous.clear();
        }
        self.buffer.as_ref().unwrap()
    }

    // Allocation invalidates bindings. A write to the existing allocation does not.
    pub fn write(&mut self, q: &Queue, next: &mut Vec<f32>) -> usize {
        let range = changed_range(&self.previous, next);
        let bytes = range.len() * 4;
        if bytes != 0 {
            q.write_buffer(
                self.buffer(),
                range.start as u64 * 4,
                bytemuck::cast_slice(&next[range]),
            );
            std::mem::swap(&mut self.previous, next);
        }
        bytes
    }

    pub fn buffer(&self) -> &Buffer {
        self.buffer.as_ref().expect("allocate before binding")
    }
}

/// Minimal contiguous upload containing every changed element. A changed
/// length also changes the packed layout, so rewrite the live prefix.
pub(crate) fn changed_range<T: PartialEq>(old: &[T], next: &[T]) -> std::ops::Range<usize> {
    if old.len() != next.len() {
        return 0..next.len();
    }
    let Some(first) = old.iter().zip(next).position(|(a, b)| a != b) else {
        return 0..0;
    };
    let suffix = old[first..]
        .iter()
        .zip(&next[first..])
        .rev()
        .take_while(|(a, b)| a == b)
        .count();
    first..next.len() - suffix
}
