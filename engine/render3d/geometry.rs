use std::rc::Rc;

/// A surface. Each of its parts is shared with the one it was before, if it
/// did not change: it is read, checked and sent again only when it did.
#[derive(Clone, Default)]
pub struct Geometry {
    pub points: Rc<Vec<[f32; 3]>>,
    pub normals: Rc<Vec<[f32; 3]>>,
    pub colors: Rc<Vec<[f32; 4]>>,
    pub indices: Rc<Vec<u32>>,
    pub lines: bool,
}
impl Geometry {
    /// From vertices that say all of theirs: place, normal, colour.
    pub fn of(vertices: &[[f32; 10]], indices: Vec<u32>, lines: bool) -> Self {
        let part = |at: usize| vertices.iter().map(|v| [v[at], v[at + 1], v[at + 2]]).collect();
        let colors = vertices.iter().map(|v| [v[6], v[7], v[8], v[9]]).collect();
        Self { points: Rc::new(part(0)), normals: Rc::new(part(3)), colors: Rc::new(colors), indices: Rc::new(indices), lines }
    }
}
