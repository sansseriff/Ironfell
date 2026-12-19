use super::{
    add,
    series::{
        tree::{BLOCK, CAP, Point, encode},
        zoom,
    },
};
use std::cell::Cell;
use wgpu::*;
#[derive(Default, Clone, Copy)]
pub struct Case {
    pub count: usize,
    levels: usize,
    raw: bool,
    pulses: bool,
    quality: bool,
    dirty: usize,
    tick: usize,
}
thread_local! { pub static CASE:Cell<Case>=Cell::default(); }
pub fn configure(name: &str) {
    let mut args = name.split('-');
    let layout = args.next().unwrap();
    let input = args.next().unwrap();
    assert!(matches!(layout, "fixed" | "auto" | "raw"));
    CASE.set(Case {
        count: 100,
        levels: if layout == "auto" { 5 } else { 1 },
        raw: layout == "raw",
        pulses: input == "pulse",
        quality: input == "quality",
        dirty: args.next().unwrap_or("0").parse().unwrap(),
        tick: 0,
    });
    super::mode("fixed");
    super::STATE.with_borrow_mut(|s| {
        if let Some(g) = &mut s.gpu {
            g.pack.lines.clear()
        }
    });
}
#[derive(Default)]
struct Level {
    pairs: Vec<u32>,
    offsets: Vec<usize>,
}
impl Level {
    fn rebuild(
        &mut self,
        p: &[Point],
        z: usize,
        block: Option<usize>,
        q: &Queue,
        buf: &Buffer,
        base: usize,
    ) {
        let first = block.unwrap_or(0);
        let last = block.map_or(256, |b| b + 1);
        if block.is_none() {
            self.offsets.resize(257, 0);
        }
        let lo = self.offsets[first];
        let hi = self.offsets[last];
        let mut words = vec![];
        for j in first..last {
            if z == 0 {
                for i in j * BLOCK..((j + 1) * BLOCK).min(CAP - 1) {
                    if p[i][1] < 1e20 && p[i + 1][1] < 1e20 {
                        words.push(i as u32 | ((i + 1) as u32) << 16);
                    }
                }
            } else {
                encode(p, j, z as f64, 1., &mut words);
            }
            self.offsets[j + 1] = lo + words.len();
        }
        let end = lo + words.len();
        self.pairs.splice(lo..hi, words);
        if end != hi {
            for v in &mut self.offsets[last + 1..] {
                *v = *v + end - hi;
            }
        }
        let upload = &self.pairs[lo..if end == hi { end } else { self.pairs.len() }];
        let bytes: Vec<_> = upload.iter().flat_map(|v| v.to_ne_bytes()).collect();
        if !bytes.is_empty() {
            q.write_buffer(buf, ((base + lo) * 4) as u64, &bytes);
        }
        add(9, bytes.len());
        add(10, last - first);
    }
}
#[derive(Default)]
struct Line {
    points: Vec<Point>,
    levels: Vec<Level>,
    tick: usize,
}
#[derive(Default)]
pub struct Pack {
    lines: Vec<Line>,
}
fn dx(id: usize, cursor: f32) -> f64 {
    (72. + 12. * (id as f32 * 2.4 + (cursor - 480.) * (0.006 + id as f32 * 0.0001)).sin()) as f64
}
fn initial(id: usize, i: usize, c: Case) -> Point {
    let [x, y] = sample(id, i);
    if c.pulses {
        let u = (((i + 23 * id) % 128) as f64 - 64.) / 14.;
        return [x, 124. - 88. * (-u * u).exp()];
    }
    if c.quality {
        if id != 0 {
            return [x, 120. + (y - 91.) * 0.45];
        }
        return [
            x,
            match i {
                32768 => 35.,
                32865 => 75.,
                32920..=32960 => {
                    if i % 2 == 0 {
                        42.
                    } else {
                        70.
                    }
                }
                33100..=33400 => 1e30,
                _ => 55.,
            },
        ];
    }
    let j = i / 512;
    [
        x,
        if i % 512 == 97 {
            y + if j % 2 == 0 { 12. } else { -12. }
        } else {
            y
        },
    ]
}
impl Pack {
    pub fn new(_: &Device, _: &Buffer) -> Self {
        Self::default()
    }
    pub fn upload_many(
        &mut self,
        q: &Queue,
        _: &mut CommandEncoder,
        samples: &Buffer,
        indices: &Buffer,
        cursor: f32,
    ) {
        let c = CASE.get();
        let full = self.lines.is_empty();
        if full {
            self.lines.resize_with(c.count, Line::default);
        }
        let count = if full { c.count } else { c.dirty };
        for j in 0..count {
            let id = (c.tick * 37 + j) % c.count;
            let line = &mut self.lines[id];
            let (r, block) = if full {
                line.points = (0..CAP).map(|i| initial(id, i, c)).collect();
                line.levels.resize_with(c.levels, Level::default);
                (0..CAP, None)
            } else {
                // Interior samples only. Endpoints would dirty both adjacent blocks.
                let k = ((37 * id + line.tick * (1 + 2 * (id % 64))) % 128) * 512 + 97;
                line.tick += 1;
                line.points[k][1] = sample(id, k)[1] + 1.5 * (dx(id, cursor) - 72.);
                add(6, 1);
                (k..k + 1, Some(k / BLOCK))
            };
            let bytes: Vec<_> = line.points[r.clone()]
                .iter()
                .flatten()
                .flat_map(|v| (*v as f32).to_ne_bytes())
                .collect();
            q.write_buffer(samples, ((id * CAP + r.start) * 8) as u64, &bytes);
            add(1, 1);
            add(2, bytes.len());
            let timer = bevy::platform::time::Instant::now();
            for (level, l) in line.levels.iter_mut().enumerate() {
                let z = if c.raw {
                    0
                } else if c.levels == 1 {
                    16
                } else {
                    1 << level
                };
                l.rebuild(&line.points, z, block, q, indices, (id * 5 + level) * CAP);
            }
            if full {
                add(13, timer.elapsed().as_micros() as usize);
            }
        }
        if !full && count > 0 {
            CASE.set(Case {
                tick: c.tick + 1,
                ..c
            });
        }
    }
    pub fn draw_many(&self, pass: &mut RenderPass<'_>, cursor: f32) {
        let z = zoom() as f64;
        let c = CASE.get();
        let level = if c.levels == 1 {
            0
        } else {
            (0..5).find(|&i| z <= (1 << i) as f64).unwrap()
        };
        add(
            14,
            if c.raw {
                0
            } else if c.levels == 1 {
                16
            } else {
                1 << level
            },
        );
        for (id, line) in self.lines.iter().enumerate() {
            let x = |screen: f64| (screen - 408. - dx(id, cursor)) / z + 408.;
            let first = line
                .points
                .partition_point(|p| p[0] < x(-2.))
                .saturating_sub(1)
                / BLOCK;
            let end = line
                .points
                .partition_point(|p| p[0] <= x(962.))
                .div_ceil(BLOCK)
                .min(256);
            let l = &line.levels[level];
            let offset = |j: usize| (((id * 5 + level) * CAP) + l.offsets[j]) as u32;
            let r = offset(first)..offset(end);
            add(8, r.len());
            add(12, 1);
            let v = id as u32 * 6;
            pass.draw(v..v + 6, r);
        }
    }
    pub fn pick(&self, x: f64, z: f32, cursor: f32) -> String {
        let p = &self.lines[0].points;
        let u = (x - dx(0, cursor) - 408.) / z as f64 + 408.;
        let i = p.partition_point(|v| v[0] < u);
        let k = if i == 0 {
            0
        } else if i == p.len() || u - p[i - 1][0] <= p[i][0] - u {
            i - 1
        } else {
            i
        };
        if p[k][1] > 1e20 {
            "null".into()
        } else {
            k.to_string()
        }
    }
}
