//! Writes `src-ui/model/text-metrics.json`: Inter's advance widths, line
//! height and baseline, measured with the layout the canvas draws with, so a
//! code model can measure text before placing it (`ui.measure`,
//! bitter-lesson `BL-15`) and its bounds match what is drawn.
//!
//!     cargo run -p iron_text --bin text_metrics --target aarch64-apple-darwin
//!
//! `tests/metrics.rs` fails when the file is stale or drifts from Parley.

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes = std::fs::read(root.join("public/fonts/Inter.ttf")).expect("Inter.ttf");
    iron_text::engine().register(bytes);
    let json = iron_text::metrics::table();
    let path = root.join(iron_text::metrics::FILE);
    std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    println!("wrote {} ({} bytes)", path.display(), std::fs::metadata(&path).unwrap().len());
}
