//! Code models for the tests: the std kernels (plot.js, bitter-lesson BL-3)
//! run as the web host runs them, through bun.

use iron_document::*;

/// Answer `r` with a kept packet, whole.
pub fn answer(store: &mut Store, r: &query::Request, kept: &str, now: f64) {
    for told in store.live_asks(&mut vec![r.clone()], now) {
        assert!(store.take_live(&query::live::addressed(told.node, told.seq, &query::live::unhex(kept))).unwrap());
    }
}

/// Run every code model the store asks for (the plot's kernel) through
/// `tests/run-kernels.ts`, answering each as the web host does, until
/// nothing more is asked.
pub fn settle(store: &mut Store) {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    let now = || CLOCK.fetch_add(1, Ordering::Relaxed) as f64 * 10.0;
    for _ in 0..6 {
        let due: Vec<query::Request> = store.advance_queries(now()).into_iter().filter(|r| query::is_code(&r.model)).collect();
        if due.is_empty() {
            return;
        }
        let jobs = serde_json::Value::Array(due.iter().map(|r| serde_json::json!({ "source": &*r.source, "input": query::to_plain(&r.input) })).collect());
        let runner = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/run-kernels.ts");
        let mut child = std::process::Command::new("bun").arg(runner).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().expect("bun runs the kernels");
        child.stdin.take().unwrap().write_all(jobs.to_string().as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let answers: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        for (r, a) in due.iter().zip(answers) {
            let said = a["payload"].as_str().unwrap();
            if a["ok"] == true {
                answer(store, r, said, now());
            } else {
                store.resolve_query(r.node, r.seq, Err(said.to_owned()));
            }
        }
    }
    store.advance_queries(now());
}

