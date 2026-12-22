use std::env;

fn main() {
    // Declare the cfg so rustc doesn't warn about an unexpected cfg
    println!("cargo::rustc-check-cfg=cfg(gpu)");
    println!("cargo::rerun-if-changed=build.rs");

    // Read the *target* from env vars. cfg!(target_os = ...) here would
    // describe the build host, which is wrong when cross-compiling.
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let nvidia = env::var_os("CARGO_FEATURE_NVIDIA").is_some();

    if os == "linux" && nvidia {
        println!("cargo::rustc-cfg=gpu");
    }
}
