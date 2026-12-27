//! Hash tables whose keys are our own: ids, addresses, short names. They are
//! found at the cost of a multiplication; nobody outside can choose the keys,
//! so the standard library's defence against that is not paid for.

/// Mixes what a key is made of into one number.
#[derive(Clone, Copy, Default)]
pub struct Spread(u64);

impl std::hash::Hasher for Spread {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.write_u64(u64::from_le_bytes(word));
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u64(v.into());
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v.into());
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
    fn write_isize(&mut self, v: isize) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        let x = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
        self.0 = x ^ (x >> 32);
    }
}

pub type HashMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<Spread>>;
pub type HashSet<K> = std::collections::HashSet<K, std::hash::BuildHasherDefault<Spread>>;
pub type NodeMap<T> = HashMap<crate::NodeId, T>;
pub type NodeSet = HashSet<crate::NodeId>;
