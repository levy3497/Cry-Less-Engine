use std::{env, process::Command};

// Declared only so Cargo downloads it before the offline importer build.
use png as _;

fn main() {
    for path in ["importer/src", "importer/Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
    // Only path remapping reaches the importer, so a distributed binary does not
    // carry the build machine's directories inside the embedded module.
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let remaps: Vec<_> = flags
        .split('\x1f')
        .filter(|f| f.starts_with("--remap-path-prefix="))
        .collect();
    let mut importer = Command::new(env::var_os("CARGO").unwrap());
    importer
        .args([
            "build",
            "--offline",
            "--locked",
            "--release",
            "-p",
            "cryless-importer",
            "--target",
            "wasm32-unknown-unknown",
            "--target-dir",
        ])
        .arg(env::var_os("OUT_DIR").unwrap())
        .env_remove("CARGO_ENCODED_RUSTFLAGS");
    if !remaps.is_empty() {
        importer.env("CARGO_ENCODED_RUSTFLAGS", remaps.join("\x1f"));
    }
    let status = importer.status().expect("start importer build");
    assert!(
        status.success(),
        "Build isolated importer with rustup target add wasm32-unknown-unknown"
    );
}
