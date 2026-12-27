//! The std kernels (plot.js, bitter-lesson BL-3) for the tests: run as the
//! web's worker runs them, through bun.

use iron_document::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};

/// A worker, which holds what programs have there as long as it lives.
pub struct Worker(Child, BufReader<std::process::ChildStdout>);
impl Worker {
    pub fn new() -> Worker {
        let runner = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/run-kernels.ts");
        let mut child = Command::new("bun").arg(runner).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("bun runs the kernels");
        let out = BufReader::new(child.stdout.take().unwrap());
        Worker(child, out)
    }
    /// `batch` as `Store::tell` has it.
    pub fn run(&mut self, batch: &[u8]) -> String {
        let hex: String = batch.iter().map(|b| format!("{b:02x}")).collect();
        writeln!(self.0.stdin.as_mut().unwrap(), "{hex}").unwrap();
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        line.trim().to_owned()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// Give the programs their turns in a new worker, until none has work.
pub fn settle(store: &mut Store) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    store.disconnect_models();
    let mut worker = None;
    for _ in 0..40 {
        let now = CLOCK.fetch_add(1, Ordering::Relaxed) as f64 * 10.;
        store.advance(now);
        let Some(batch) = store.hand_out(now) else { return };
        let answer = worker.get_or_insert_with(Worker::new).run(&store.tell(&batch));
        store.take_in(&query::live::unhex(&answer)).unwrap();
    }
    panic!("the programs never rest");
}
