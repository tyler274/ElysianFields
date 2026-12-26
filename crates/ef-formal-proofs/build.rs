//! Declares `cfg(kani)` so strict `unexpected_cfgs` checks stay clean outside Kani.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(kani)");
    println!("cargo::rerun-if-changed=build.rs");
}
