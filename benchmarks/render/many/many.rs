#[derive(Default)]
pub struct Line {
    points: Vec<[f64; 2]>,
    tree: Tree,
    packed: Vec<u32>,
    tick: usize,
}
fn sample(id: usize, k: usize) -> [f64; 2] {
    let t = k as f64 / (CAP - 1) as f64;
    let p = t * std::f64::consts::TAU;
    let phase = id as f64 * 2.4;
    [
        816. * t,
        91. - 42. * ((4 + id % 6) as f64 * p + phase).sin() * (-0.65 * t).exp()
            - 6. * (51. * p + phase).cos(),
    ]
}
impl Pack {
    pub fn upload_many(
        &mut self,
        q: &Queue,
        enc: &mut CommandEncoder,
        samples: &Buffer,
        indices: &Buffer,
        cursor: f32,
    ) {
        let case = CASE.get();
        let full = self.lines.is_empty();
        if full {
            self.lines.resize_with(case.count, Line::default);
        }
        if !full && !case.stream {
            return;
        }
        for id in 0..case.count {
            let line = &mut self.lines[id];
            let r = if full {
                line.points = (0..CAP).map(|k| sample(id, k)).collect();
                for j in 0..case.blocks {
                    let k = point(j);
                    line.points[k] = edited(line.points[k], j, 12.);
                }
                0..CAP
            } else {
                let j = (id * 37 + line.tick * (1 + 2 * (id % 64))) % case.blocks;
                line.tick += 1;
                let k = point(j);
                line.points[k] = edited(
                    sample(id, k),
                    j,
                    18. * (id as f64 * 2.4 + (cursor as f64 - 480.) * (0.006 + id as f64 * 0.0001))
                        .sin(),
                );
                add(6, 1);
                k..k + 1
            };
            let data: Vec<_> = line.points[r.clone()]
                .iter()
                .flatten()
                .flat_map(|v| (*v as f32).to_ne_bytes())
                .collect();
            q.write_buffer(samples, ((id * CAP + r.start) * 8) as u64, &data);
            add(1, 1);
            add(2, data.len());
            let points = std::mem::take(&mut line.points);
            let mut tree = std::mem::take(&mut line.tree);
            let blocks = self.update(id, &mut tree, &points, r, 1., q, indices);
            add(10, blocks);
            self.lines[id].points = points;
            self.lines[id].tree = tree;
        }
        if case.gpu {
            self.prepare(enc);
        }
    }
    pub fn draw_many(&self, pass: &mut RenderPass<'_>) {
        let case = CASE.get();
        for (i, line) in self.lines.iter().enumerate() {
            let start = i as u32 * 6;
            if case.gpu {
                pass.draw_indirect(&self.args, i as u64 * 16);
                add(12, 1);
            } else if case.cpu {
                pass.draw(start..start + 6, 0..line.packed.len() as u32);
                add(12, 1);
            } else {
                line.tree.draws(&line.points, 1., 72., |range| {
                    pass.draw(start..start + 6, range);
                    add(12, 1);
                });
            }
        }
    }
}
