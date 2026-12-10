//! The advance table a code model measures with (`metrics.rs`, bitter-lesson
//! `BL-15`): kept current, and close to what Parley lays out.

use std::path::PathBuf;

fn setup() -> serde_json::Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    iron_text::engine().register(std::fs::read(root.join("public/fonts/Inter.ttf")).unwrap());
    serde_json::from_str(&std::fs::read_to_string(root.join(iron_text::metrics::FILE)).expect("run the text_metrics bin")).unwrap()
}

#[test]
fn the_kept_table_is_current() {
    let kept = setup();
    assert_eq!(kept, iron_text::metrics::table(), "{} is stale: cargo run -p iron_text --bin text_metrics", iron_text::metrics::FILE);
}

/// What `ui.measure` computes (`src-ui/model/text-measure.ts`): advances plus pair kerning.
#[test]
fn summed_advances_are_within_two_percent_of_the_layout() {
    let kept = setup();
    let labels = [
        "Cascade −3 dB frequency (kHz)", "Temperature T (J/k_B)", "0.075", "-0.1125", "Global min clearance (mm)",
        "Onsager Tc = 2/ln(1+√2) ≈ 2.269", "SIG → L2 via", "Polychromatic RMS spot radius 12.4 µm", "WAVE", "Ta Ty Vo AV",
        "Magnetization per spin  m = Σs/N", "f₃dB = 1/(2πRC)",
    ];
    for w in iron_text::metrics::WEIGHTS {
        let t = &kept["weights"][(w as u32).to_string()];
        for s in labels {
            let cs: Vec<char> = s.chars().collect();
            let adv: f64 = cs.iter().map(|c| t["advances"][c.to_string()].as_f64().unwrap_or_else(|| t["fallback"].as_f64().unwrap())).sum();
            let kern: f64 = cs.windows(2).filter_map(|p| t["kern"][format!("{}{}", p[0], p[1])].as_f64()).sum();
            let sum = (adv + kern) * 100.0;
            let laid = iron_text::metrics::width(s, w);
            assert!((sum - laid).abs() <= laid * 0.02 + 1.0, "{s:?} at {w}: summed {sum:.1}, laid out {laid:.1}");
        }
    }
}

