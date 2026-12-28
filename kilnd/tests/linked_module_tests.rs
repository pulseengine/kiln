//! Components whose core modules import from each other run once meld fused them.
//!
//! The components in `fixtures/linked_modules` end with 0 in wasmtime 51.0.2.
//! The `.fused.wasm` files are `meld fuse --reproducible` of them, meld 0.73.0.
#![cfg(feature = "std")]

use std::{
    path::Path,
    process::{Command, Output},
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/linked_modules");

fn run(args: &[&str], file: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kiln")).args(args).arg(file).output().unwrap()
}

// rivet: verifies SR-7
#[test]
fn fused_components_run() {
    for name in ["own_memory", "own_global"] {
        let file = format!("{FIXTURES}/{name}.fused.wasm");
        let out = run(&["--function", "run"], Path::new(&file));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{name}: {stderr}");
    }
}
