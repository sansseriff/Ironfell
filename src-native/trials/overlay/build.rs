fn main() {
    #[cfg(target_os = "linux")]
    {
        println!("cargo:rerun-if-changed=src/underlay.c");
        cc::Build::new().file("src/underlay.c").compile("underlay");
        println!("cargo:rustc-link-lib=wayland-client");
    }
}
