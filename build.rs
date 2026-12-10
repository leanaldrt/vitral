// Embeds the application icon and name into vitral.exe on Windows.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/windows");

    let var = |key: &str| std::env::var(key).unwrap_or_default();
    // windres belongs to the MinGW toolchain, which is how Windows is built.
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "gnu" {
        return;
    }
    let object = PathBuf::from(var("OUT_DIR")).join("vitral-resources.o");
    let status = Command::new("windres")
        .args(["--include-dir", "data/windows", "--output-format=coff"])
        .args(["--input", "data/windows/vitral.rc", "--output"])
        .arg(&object)
        .status()
        .expect("cannot run windres");
    assert!(status.success(), "windres failed on data/windows/vitral.rc");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
