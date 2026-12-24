//! `cle test`: the tests of a game are Rust, in the game; see `cryless::play`.

use crate::build;
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs the tests of the game. The error tells which failed and why.
pub fn test(project: &Path) -> Result<String, String> {
    // First the compile errors, one line each.
    build(project, |cargo| {
        cargo.arg("--all-targets");
    })?;
    let output = Command::new("cargo")
        .args(["test", "--manifest-path", "Cargo.toml"])
        .current_dir(project)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    let report = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() {
        return Err(if report.is_empty() {
            String::from_utf8_lossy(&output.stderr).trim().to_owned()
        } else {
            report
        });
    }
    let ran = report
        .lines()
        .any(|line| line.starts_with("test ") && line.ends_with(" ok"));
    if !ran {
        return Err("there are no tests; write them in src/tests.rs, see the guide".into());
    }
    Ok(report)
}
