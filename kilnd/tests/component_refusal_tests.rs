//! kiln runs core modules. It refuses every component that meld did not fuse
//! into one, and nothing of the component runs.
#![cfg(feature = "std")]

use std::{path::PathBuf, process::Command};

use kilnd::{KilndConfig, KilndEngine};

const ADVICE: &str = "fuse it with meld first (`meld fuse --exports world in.wasm -o out.wasm`)";
/// Would trap at the start of the component, and again in `run`.
const TRAPS: &str = "(core module $t (func $s unreachable) (start $s)
                       (func (export \"run\") (result i32) unreachable))
                     (core instance $i (instantiate $t))";
const RUN: &str = r#"(func $run (result (result)) (canon lift (core func $i "run")))
                     (instance $ri (export "run" (func $run)))
                     (export "wasi:cli/run@0.2.6" (instance $ri))"#;

fn components() -> Vec<(&'static str, Vec<u8>)> {
    let wat = |text: &str| wat::parse_str(text).expect("test component encodes");
    vec![
        ("plain", wat(&format!("(component {TRAPS} {RUN})"))),
        (
            "nested",
            wat(&format!(
                "(component (component $n {TRAPS}) (instance (instantiate $n)))"
            )),
        ),
        ("module", wat("(component (core module))")),
        ("empty", wat("(component)")),
        // Only the header is a component's; the rest is cut off or wrong.
        ("header", vec![0, 0x61, 0x73, 0x6d, 0x0d, 0, 1, 0, 1, 0x7f]),
        // The version of an older draft
        ("draft", vec![0, 0x61, 0x73, 0x6d, 0x0a, 0, 1, 0]),
    ]
}

fn file(name: &str, wasm: &[u8]) -> PathBuf {
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("refusal-{name}.wasm"));
    std::fs::write(&file, wasm).unwrap();
    file
}

/// No option leads around the refusal.
// rivet: verifies SR-124
#[test]
fn a_component_is_refused_whatever_the_options_say() {
    for (name, wasm) in components() {
        let file = file(name, &wasm);
        for options in [
            &[][..],
            &["--wasi"],
            &["--component"],
            &["--wasi", "--component", "--interface", "wasi:cli/run"],
            &["--invoke", "wasi:cli/run@0.2.6"],
            &["--function", "run"],
            &["--fuel", "1000", "--memory", "1048576"],
            &["--no-std"],
            &["--verbose"],
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
                .args(options)
                .arg(&file)
                .env_remove("RUST_LOG")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{name} {options:?}: {stderr}");
            assert!(out.stdout.is_empty(), "{name} {options:?}");
            assert!(stderr.contains(ADVICE), "{name} {options:?}: {stderr}");
            assert!(!stderr.contains("unreachable"), "{name} {options:?}");
        }
    }
}

/// A program that embeds kilnd gets the same refusal.
// rivet: verifies SR-124
#[test]
#[serial_test::serial]
fn a_component_is_refused_in_the_library() {
    for (name, wasm) in components() {
        let mut config = KilndConfig::default();
        config.module_path = Some(file(&format!("lib-{name}"), &wasm).display().to_string());
        let error = KilndEngine::new(config).unwrap().execute_module().unwrap_err();
        assert!(error.to_string().contains(ADVICE), "{name}: {error}");
    }
}

/// A version that belongs to neither is no component: fusing would not help.
// rivet: verifies SR-124
#[test]
fn an_unknown_version_is_not_called_a_component() {
    let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .arg(file("version-2", &[0, 0x61, 0x73, 0x6d, 2, 0, 0, 0]))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("meld"), "{stderr}");
}

/// The harness for witness reads its module from the environment.
// rivet: verifies SR-124
#[test]
fn a_component_is_refused_by_the_witness_harness() {
    let (name, wasm) = components().remove(0);
    let output = std::env::temp_dir().join(format!("refusal-witness-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .env("WITNESS_MODULE", file(&format!("witness-{name}"), &wasm))
        .env("WITNESS_OUTPUT", &output)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(ADVICE), "{stderr}");
    assert!(!output.exists());
}

/// Fusing would not help here, so the message names the size.
#[test]
fn a_file_over_8_mib_is_refused_with_the_limit() {
    let mut wasm = vec![0, 0x61, 0x73, 0x6d, 1, 0, 0, 0];
    wasm.resize((8 << 20) + 1, 0);
    let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .arg(file("big", &wasm))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("larger than 8 MiB"), "{stderr}");
}
