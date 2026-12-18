// Typed experimental producer output. Only the test transport uses JSON.
use super::{CAP, MODE, STATE, add, bump, region};
use iron_document::{NodeId, Store};
use std::{cell::RefCell, ops::Range};
type Point = [f64; 2];

#[derive(Default)]
struct Series {
    points: Vec<Point>,
    revision: u64,
    dirty: Option<Range<usize>>,
}
impl Series {
    fn replace(&mut self, revision: u64, points: Vec<Point>) {
        if revision <= self.revision {
            return;
        }
        assert!((2..=CAP).contains(&points.len()));
        self.revision = revision;
        self.dirty = Some(0..points.len());
        self.points = points;
        add(0, 1);
    }
    fn write(&mut self, revision: u64, start: usize, points: &[Point]) {
        if revision <= self.revision {
            return;
        }
        let r = start..start + points.len();
        self.points[r.clone()].copy_from_slice(points);
        self.revision = revision;
        self.dirty = Some(match self.dirty.take() {
            Some(old) => old.start.min(start)..old.end.max(r.end),
            None => r,
        });
        add(6, 1);
    }
    fn pick(&self, x: f64) -> usize {
        // Nondecreasing X. Return the original sample index, ties to the left.
        let i = self.points.partition_point(|p| p[0] < x);
        if i == 0 {
            return 0;
        }
        if i == self.points.len() || x - self.points[i - 1][0] <= self.points[i][0] - x {
            i - 1
        } else {
            i
        }
    }
}
struct Chart {
    scale: u32,
    paint: [f32; 4],
    clip: [f32; 2],
    ids: [NodeId; 5],
    data: [Series; 3],
    original: Vec<Point>,
    cursor: Option<f32>,
}
thread_local! {static CHART:RefCell<Option<Chart>>=const{RefCell::new(None)};}

pub fn active() -> bool {
    MODE.get() >= 5
}
pub fn owns(id: NodeId) -> bool {
    CHART.with_borrow(|c| c.as_ref().is_some_and(|c| c.ids.contains(&id)))
}
pub fn output(cmd: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(cmd).unwrap();
    CHART.with_borrow_mut(|slot| {
        if let Some(ids) = v["ids"].as_array() {
            let ids = std::array::from_fn(|i| ids[i].as_str().unwrap().parse().unwrap());
            let mut data: [Series; 3] = Default::default();
            for (i, s) in data.iter_mut().enumerate() {
                s.replace(1, serde_json::from_value(v["samples"][i].clone()).unwrap());
            }
            let original = data[1].points.clone();
            *slot = Some(Chart {
                scale: v["scale"].as_u64().unwrap() as u32,
                paint: [194. / 255., 78. / 255., 23. / 255., 1.],
                clip: [0., 960.],
                ids,
                data,
                original,
                cursor: None,
            });
            return "true".into();
        }
        let c = slot.as_mut().unwrap();
        let b = &mut c.data[1];
        if let Some(x) = v["pick"].as_f64() {
            let x = x - STATE.with_borrow(|s| s.dx[1]) as f64;
            return b.pick(x).to_string();
        }
        if let Some(paint) = v.get("paint") {
            c.paint = serde_json::from_value(paint.clone()).unwrap();
            c.clip = serde_json::from_value(v["clip"].clone()).unwrap();
            STATE.with_borrow_mut(|s| s.uniform = true);
            return "true".into();
        }
        let rev = v["revision"].as_u64().unwrap();
        let points: Vec<Point> = serde_json::from_value(v["points"].clone()).unwrap();
        if let Some(start) = v["start"].as_u64() {
            b.write(rev, start as usize, &points);
        } else {
            b.replace(rev, points);
            c.original = b.points.clone();
        }
        if b.dirty.is_some() {
            STATE.with_borrow_mut(|s| s.mask = true);
        }
        b.revision.to_string()
    })
}
pub fn reset() {
    CHART.with_borrow_mut(|c| {
        let c = c.as_mut().unwrap();
        if c.cursor.take().is_some() {
            c.data[1].points.clone_from(&c.original);
        }
        for s in &mut c.data {
            s.dirty = Some(0..s.points.len());
        }
    });
}
pub fn sync(store: &Store) {
    CHART.with_borrow_mut(|slot| {
        let c = slot.as_mut().unwrap();
        let dx = [0, 2, 3, 4].map(|i| {
            store
                .resolved(c.ids[i], "transform2d.x".parse().unwrap())
                .unwrap()
                .as_f64()
                .unwrap() as f32
        });
        STATE.with_borrow_mut(|s| {
            if s.dx[..3] != dx[..3] {
                s.mask = true;
            }
            if s.dx != dx {
                s.uniform = true;
                s.dx = dx;
            }
            if MODE.get() == 6 && c.cursor != Some(dx[3]) && c.original.len() >= 128 {
                c.cursor = Some(dx[3]);
                let start = region(c.original.len()).start;
                let points: [Point; 128] = std::array::from_fn(|k| {
                    let [x, y] = c.original[start + k];
                    [x, bump(y, k, dx[3])]
                });
                let b = &mut c.data[1];
                b.write(b.revision + 1, start, &points);
                s.mask = true;
            }
        });
    });
}
pub fn upload(q: &wgpu::Queue, buffer: &wgpu::Buffer, counts: &mut [usize; 3]) {
    CHART.with_borrow_mut(|slot| {
        for (i, s) in slot.as_mut().unwrap().data.iter_mut().enumerate() {
            counts[i] = s.points.len();
            let Some(r) = s.dirty.take() else { continue };
            let mut bytes = Vec::with_capacity(r.len() * 8);
            for p in &s.points[r.clone()] {
                for v in p {
                    bytes.extend_from_slice(&(*v as f32).to_ne_bytes());
                }
            }
            q.write_buffer(buffer, ((i * CAP + r.start) * 8) as u64, &bytes);
            add(1, 1);
            add(2, bytes.len());
        }
    });
}
pub fn scale() -> u32 {
    CHART.with_borrow(|c| c.as_ref().unwrap().scale)
}
pub fn uniform(dx: [f32; 4]) -> Vec<u8> {
    CHART.with_borrow(|c| {
        let c = c.as_ref().unwrap();
        let params = [dx, c.paint, [c.clip[0], c.clip[1], c.scale as f32, 0.]];
        params
            .into_iter()
            .flatten()
            .flat_map(f32::to_ne_bytes)
            .collect()
    })
}
