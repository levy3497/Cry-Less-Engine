use std::{env, process::Command};

fn main() {
    for path in ["importer/src", "importer/Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let status = Command::new(env::var_os("CARGO").unwrap())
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
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .expect("start importer build");
    assert!(
        status.success(),
        "Build isolated importer with rustup target add wasm32-unknown-unknown"
    );
}
