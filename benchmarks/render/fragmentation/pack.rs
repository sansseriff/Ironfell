use super::{
    add,
    series::tree::{BLOCK, CAP, Tree},
};
use std::{cell::Cell, ops::Range};
use wgpu::*;
#[derive(Clone, Copy, Default)]
pub struct Case {
    pub cpu: bool,
    pub gpu: bool,
    pub blocks: usize,
    pub stream: bool,
    pub tick: usize,
}
thread_local! {pub static CASE:Cell<Case>=Cell::default();}
pub fn configure(name: &str) {
    let mut it = name.split('-');
    let layout = it.next().unwrap();
    assert!(matches!(layout, "repair" | "cpu" | "gpu"));
    let blocks = it.next().unwrap().parse().unwrap();
    assert!(blocks <= 128);
    CASE.set(Case {
        cpu: layout == "cpu",
        gpu: layout == "gpu",
        blocks,
        stream: it.next() == Some("live"),
        tick: 0,
    });
    super::mode("fixed");
}
pub fn point(j: usize) -> usize {
    j * 2 * BLOCK + 97
}
pub fn edited(mut p: [f64; 2], j: usize, phase: f64) -> [f64; 2] {
    p[1] += if j % 2 == 0 { phase } else { -phase };
    p
}
pub struct Pack {
    table: Buffer,
    pub args: Buffer,
    compute: ComputePipeline,
    bind: BindGroup,
    packed: Vec<u32>,
    window: Range<usize>,
    changed: bool,
}
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_ne_bytes()).collect()
}
impl Pack {
    pub fn new(d: &Device, indices: &Buffer) -> Self {
        let make = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                label: Some("series gather"),
                usage,
                size,
                mapped_at_creation: false,
            })
        };
        let table = make(257 * 8, BufferUsages::COPY_DST | BufferUsages::STORAGE);
        let args = make(16, BufferUsages::STORAGE | BufferUsages::INDIRECT);
        let shader = d.create_shader_module(include_wgsl!("pack.wgsl"));
        let compute = d.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("series gather"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &compute.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: indices.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: table.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: args.as_entire_binding(),
                },
            ],
        });
        Self {
            table,
            args,
            compute,
            bind,
            packed: vec![],
            window: 0..0,
            changed: false,
        }
    }
    pub fn update(
        &mut self,
        tree: &mut Tree,
        p: &[[f64; 2]],
        r: Range<usize>,
        scale: f64,
        q: &Queue,
        buf: &Buffer,
    ) -> usize {
        let case = CASE.get();
        let full = r == (0..p.len());
        let mut upload = |offset: usize, w: &[u32]| {
            if !w.is_empty() {
                q.write_buffer(buf, ((5 * 2 * CAP + offset) * 4) as u64, &bytes(w));
                add(9, 4 * w.len());
            }
        };
        let mut work = 0;
        if case.cpu {
            if full {
                work = tree.update(p, r, scale, true, |_, w| {
                    self.packed.clear();
                    self.packed.extend_from_slice(w);
                    upload(0, w)
                });
            } else {
                // Repair exactly the affected runs. Length-preserving changes only
                // touch that interval. Otherwise the following packed indices move.
                let first = r.start.saturating_sub(1) / BLOCK;
                let last = r.end.div_ceil(BLOCK).min(tree.levels[0].len());
                let lo = tree.levels[0][first].start as usize;
                let hi = tree.levels[0][last - 1].end as usize;
                let mut replacement = vec![];
                for j in first..last {
                    let start = lo + replacement.len();
                    super::series::tree::encode(p, j, 16., scale, &mut replacement);
                    tree.levels[0][j] = start as u32..(lo + replacement.len()) as u32;
                }
                let end = lo + replacement.len();
                self.packed.splice(lo..hi, replacement);
                if end != hi {
                    for slot in &mut tree.levels[0][last..] {
                        *slot = (slot.start as usize + end - hi) as u32
                            ..(slot.end as usize + end - hi) as u32;
                    }
                }
                upload(
                    lo,
                    &self.packed[lo..if end == hi { end } else { self.packed.len() }],
                );
                work = last - first;
            }
        } else {
            work += tree.update(p, r.clone(), scale, true, &mut upload);
            if full {
                // Reproduce the repair slots left by the same history of one-point edits.
                for j in 0..case.blocks {
                    let k = point(j);
                    work += tree.update(p, k..k + 1, scale, true, &mut upload);
                }
            }
            if case.gpu {
                let blocks = r.start.saturating_sub(1) / BLOCK
                    ..r.end.div_ceil(BLOCK).min(tree.levels[0].len());
                let data: Vec<_> = tree.levels[0][blocks.clone()]
                    .iter()
                    .flat_map(|v| [v.start, v.end])
                    .collect();
                q.write_buffer(&self.table, (blocks.start * 8) as u64, &bytes(&data));
                add(13, data.len() * 4);
                self.changed = true;
            }
        }
        work
    }
    pub fn prepare(&mut self, q: &Queue, enc: &mut CommandEncoder, window: Range<usize>) {
        if self.window != window {
            q.write_buffer(
                &self.table,
                2048,
                &bytes(&[window.start as u32, window.end as u32]),
            );
            add(13, 8);
            self.window = window;
            self.changed = true;
        }
        if self.changed {
            let mut pass = enc.begin_compute_pass(&ComputePassDescriptor {
                label: Some("series gather"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compute);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            self.changed = false;
            add(14, 1);
        }
    }
}
