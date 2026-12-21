// Evaluate trusted library definitions at build time only. No JS host in
// native document loading, no generated files in the source tree.
fn main() {
    println!("cargo:rerun-if-changed=src/std");
    println!("cargo:rerun-if-changed=compile-components.ts");
    let status = std::process::Command::new("bun")
        .arg("compile-components.ts")
        .arg(std::env::var_os("OUT_DIR").unwrap())
        .status()
        .expect("Bun is required to compile the standard Iron library");
    assert!(status.success(), "standard component compilation failed");
}
