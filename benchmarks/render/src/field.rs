//! Same object-space polygons and edits for both renderers.
//! A shuffled grid scatters an upload-friendly prefix across the image.
use std::f32::consts::TAU;
pub const W: u32 = 2048;
pub const H: u32 = 1536;
pub const SIDES: usize = 16;
pub type Polygon = [[f32; 2]; SIDES + 1];
#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Transform,
    Paint,
    Path,
}

pub struct Field {
    pub paths: Vec<Polygon>,
    pub poses: Vec<[f32; 4]>,
    pub colors: Vec<[u8; 4]>,
    radius: f32,
}
fn polygon(radius: f32, deformation: f32) -> Polygon {
    let mut points = [[0.; 2]; SIDES + 1];
    for (i, p) in points[1..].iter_mut().enumerate() {
        let a = TAU * i as f32 / SIDES as f32;
        let r = radius
            * if i % 2 == 0 {
                1.
            } else {
                0.64 + 0.25 * deformation
            };
        *p = [a.cos() * r, a.sin() * r];
    }
    points
}
impl Field {
    pub fn new(n: usize) -> Self {
        let cols = (n as f32 * W as f32 / H as f32).sqrt().ceil() as usize;
        let dx = W as f32 / cols as f32;
        let dy = H as f32 / n.div_ceil(cols) as f32;
        let radius = dx.min(dy) * 0.45;
        let mut poses: Vec<_> = (0..n)
            .map(|i| {
                [
                    (i % cols) as f32 * dx + dx / 2.,
                    (i / cols) as f32 * dy + dy / 2.,
                    1.,
                    0.,
                ]
            })
            .collect();
        let mut seed = 42u32;
        for i in (1..n).rev() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            poses.swap(i, seed as usize % (i + 1));
        }
        Self {
            poses,
            paths: (0..n)
                .map(|i| polygon(radius, (i as f32).sin() * 0.5))
                .collect(),
            colors: vec![[35, 175, 235, 255]; n],
            radius,
        }
    }
    pub fn change(&mut self, edit: Edit, count: usize, frame: usize) {
        for i in 0..count {
            let t = frame as f32 * 0.08 + i as f32 * 1.23;
            match edit {
                Edit::Transform => self.poses[i][2..].copy_from_slice(&[t.cos(), t.sin()]),
                Edit::Paint => self.colors[i] = [(128. + 120. * t.sin()) as u8, 100, 220, 255],
                Edit::Path => self.paths[i] = polygon(self.radius, t.sin()),
            }
        }
    }
}
#[test]
fn deterministic_sparse_edits() {
    let mut a = Field::new(100);
    let b = Field::new(100);
    for edit in [Edit::Transform, Edit::Paint, Edit::Path] {
        a.change(edit, 3, 7);
    }
    assert_eq!(a.poses[3..], b.poses[3..]);
    assert_eq!(a.colors[3..], b.colors[3..]);
    assert_eq!(a.paths[3..], b.paths[3..]);
    assert_ne!(a.paths[0], b.paths[0]);
    assert_ne!(a.colors[0], b.colors[0]);
    assert_ne!(a.poses[0], b.poses[0]);
}
