// Offline geometric estimate. Build with the probe's own sample and tree
// functions to avoid duplicating their formulas or adding GPU instrumentation.
include!("inputs.rs");

fn main() {
    let mut area = [0.; 5];
    let mut count = 0;
    for id in 0..100 {
        let mut points: Vec<_> = (0..CAP).map(|k| sample(id, k)).collect();
        for j in 0..128 {
            let k = point(j);
            points[k] = edited(points[k], j, 12.);
        }
        let mut pairs = vec![];
        for j in 0..256 {
            encode(&points, j, 16., 1., &mut pairs);
        }
        for pair in pairs {
            let a = points[(pair & 65535) as usize];
            let b = points[(pair >> 16) as usize];
            let dx = (a[0] - b[0]).abs();
            let dy = (a[1] - b[1]).abs();
            for (i, (n, pad)) in [(1., 1.5), (2., 1.5), (4., 1.5), (1., 1.25), (1., 4.)]
                .into_iter()
                .enumerate()
            {
                area[i] += n * (dx / n + 2. * pad) * (dy / n + 2. * pad);
            }
            count += 1;
        }
    }
    println!(r#"{{"segments":{count},"quadArea":{area:?}}}"#);
}
