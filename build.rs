use std::env;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(gpu)");
    println!("cargo::rerun-if-changed=build.rs");

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let nvidia = env::var_os("CARGO_FEATURE_NVIDIA").is_some();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap();

    if (os == "linux" && nvidia) || (os == "macos" && arch == "aarch64") {
        println!("cargo::rustc-cfg=gpu");
    }
}
