mod backends;
mod field;
mod gpu;
use backends::*;
use field::*;
use gpu::*;
use serde_json::{Value, json};
use std::time::Instant;

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn stats(mut values: Vec<f64>) -> Value {
    values.sort_by(f64::total_cmp);
    let p = |percent: usize| values[(values.len() * percent).div_ceil(100) - 1];
    json!({"p50":p(50),"p95":p(95),"max":p(100)})
}
fn run(
    g: &Gpu,
    n: usize,
    frames: usize,
    edit: Edit,
    count: usize,
    retained: bool,
) -> (Value, Vec<u8>) {
    let mut field = Field::new(n);
    let start = Instant::now();
    let mut backend: Box<dyn Backend> = if retained {
        Box::new(Retained::new(g, &field))
    } else {
        Box::new(Vello::new(g, &field))
    };
    let setup = ms(start);
    let queries = g.queries(frames as u32);
    let mut samples = Vec::with_capacity(frames);
    let mut pending = None;
    let mut first = 0.;
    let mut clock = Instant::now();
    const WARM: usize = 10;
    for i in 0..WARM + frames {
        if i == WARM {
            g.wait(None);
            pending = None;
            clock = Instant::now();
        }
        let start = Instant::now();
        field.change(edit, count, i + 1);
        let mutated = Instant::now();
        backend.prepare(g, &field, edit, count);
        let prepared = Instant::now();
        let mut e = g.device.create_command_encoder(&Default::default());
        let query = queries.as_ref().filter(|_| i >= WARM);
        if let Some(q) = query {
            e.write_timestamp(q, 2 * (i - WARM) as u32);
        }
        backend.encode(g, &mut e);
        if let Some(q) = query {
            e.write_timestamp(q, 2 * (i - WARM) as u32 + 1);
        }
        let cmd = e.finish();
        let encoded = Instant::now();
        let index = g.queue.submit([cmd]);
        let submitted = Instant::now();
        if i == 0 {
            g.wait(None);
            first = ms(start);
        }
        if let Some(prev) = pending.replace(index) {
            g.wait(Some(prev));
        }
        if i >= WARM {
            samples.push([start, mutated, prepared, encoded, submitted, Instant::now()]);
        }
    }
    g.wait(None);
    let mean = ms(clock) / frames as f64;
    let upload = match edit {
        Edit::Transform => 16,
        Edit::Paint => 4,
        Edit::Path => size_of::<Polygon>(),
    } * count;
    let mut report = json!({
        "renderer": if retained { "retained" } else { "vello_gpu" },
        "edit": format!("{edit:?}"),
        "changed": count,
        "update_bytes": retained.then_some(upload),
        "setup_ms": setup,
        "first_frame_ms": first,
        "mean_drained_ms": mean,
        "gpu_ms": queries.as_ref().map(|q| stats(g.times(q)))
    });
    for (key, a, b) in [
        ("mutation_ms", 0, 1),
        ("prepare_ms", 1, 2),
        ("encode_ms", 2, 3),
        ("submit_ms", 3, 4),
        ("host_ms", 0, 4),
        ("wait_ms", 4, 5),
        ("interval_ms", 0, 5),
    ] {
        report[key] = stats(
            samples
                .iter()
                .map(|s| (s[b] - s[a]).as_secs_f64() * 1000.)
                .collect(),
        );
    }
    (report, g.pixels())
}
fn main() {
    let arg = |i, default| {
        std::env::args()
            .nth(i)
            .map(|s| s.parse::<usize>().unwrap())
            .unwrap_or(default)
    };
    let n = arg(1, 10000);
    let frames = arg(2, 120);
    assert!((1..=100000).contains(&n) && (1..=1024).contains(&frames));
    let g = futures_lite::future::block_on(Gpu::new());
    let mut results = vec![];
    let mut counts = vec![0, 1, n / 10000, n / 1000, n / 100, n / 10, n / 2, n];
    counts.sort();
    counts.dedup();
    for edit in [Edit::Transform, Edit::Paint, Edit::Path] {
        for &count in &counts {
            if count == 0 && !matches!(edit, Edit::Transform) {
                continue;
            }
            let (a, left) = run(&g, n, frames, edit, count, true);
            let (b, right) = run(&g, n, frames, edit, count, false);
            let error = left
                .iter()
                .zip(&right)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum::<u64>() as f64
                / left.len() as f64;
            assert!(
                left.iter().any(|&v| v != 0) && right.iter().any(|&v| v != 0) && error < 15.,
                "invalid images, MAE {error}"
            );
            eprintln!(
                "{edit:?} {count}: {} {} MAE {error:.2}",
                a["mean_drained_ms"], b["mean_drained_ms"]
            );
            results.push(json!({"rgba_mae":error,"retained":a,"vello":b}));
        }
    }
    println!(
        "{}",
        json!({"adapter":g.info.name,"backend":format!("{:?}",g.info.backend),"objects":n,"frames":frames,"size":[W,H],"results":results})
    );
}

#[test]
#[ignore = "requires a GPU"]
fn incremental_matches_fresh() {
    let g = futures_lite::future::block_on(Gpu::new());
    let mut f = Field::new(128);
    let mut retained = Retained::new(&g, &f);
    let draw = |b: &mut Retained| {
        let mut e = g.device.create_command_encoder(&Default::default());
        b.encode(&g, &mut e);
        g.queue.submit([e.finish()]);
        g.pixels()
    };
    let mut last = draw(&mut retained);
    for edit in [Edit::Transform, Edit::Paint, Edit::Path] {
        f.change(edit, 1, 9);
        retained.prepare(&g, &f, edit, 1);
        let pixels = draw(&mut retained);
        assert!(pixels != last, "{edit:?} did not affect output");
        assert!(
            pixels == draw(&mut Retained::new(&g, &f)),
            "{edit:?} left stale pixels"
        );
        last = pixels;
    }
}

// Run the same indexed forward renderer without an app, ECS, or Bevy dependency.
#[cfg(test)]
#[path = "../../../core/render/retained_buffer.rs"]
mod retained_buffer;
#[cfg(test)]
#[path = "../../../core/render/pool.rs"]
mod pool;
#[cfg(test)]
#[path = "../../../core/render/target.rs"]
mod target;
#[cfg(test)]
#[path = "../../../engine/render3d/forward.rs"]
mod forward;
#[cfg(test)]
#[path = "../coax3d/metal_test.rs"]
mod metal_test;
#[cfg(test)]
#[path = "../coax3d/workloads.rs"]
mod workloads;
