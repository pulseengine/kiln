//! `--fuel` and `--memory` hold for core modules and for components that meld
//! fused into one.

use std::{
    fs,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

const KILN: &str = env!("CARGO_BIN_EXE_kiln");

const LOOP: &str = "(loop (br 0))";
/// Traps when 100 more pages are refused.
const GROW: &str = "(if (i32.eq (memory.grow (i32.const 100)) (i32.const -1)) (then unreachable))";

/// A core module with the entry point of a fused command component.
fn fused(body: &str) -> String {
    format!(
        r#"(module (memory 1)
    (func (export "wasi:cli/run@0.2.0#run") (result i32) {body} i32.const 0))"#
    )
}

/// Runs kiln and ends it after 30 seconds. kiln starts no processes of its own.
fn kiln(name: &str, wat: &str, options: &[&str]) -> Output {
    let path = std::env::temp_dir().join(format!("kiln_limits_{name}_{}.wasm", std::process::id()));
    fs::write(&path, wat::parse_str(wat).expect("fixture must assemble")).unwrap();
    let mut child = Command::new(KILN)
        .args(options)
        .arg(&path)
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    let ended = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if Instant::now() > end {
            child.kill().unwrap();
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = child.wait_with_output().unwrap();
    let _ = fs::remove_file(&path);
    assert!(
        ended,
        "{name}: kiln {options:?} did not end within 30 seconds"
    );
    out
}

#[test]
fn a_fused_component_and_a_module_keep_their_limits() {
    for (name, options) in [
        ("fused", vec!["--wasi"]),
        ("module", vec!["--function", "f"]),
    ] {
        let wat = |body: &str| match name {
            "fused" => fused(body),
            _ => format!(r#"(module (memory 1) (func (export "f") {body}))"#),
        };
        let with = |limit: &[&'static str]| [&options[..], limit].concat();

        let out = kiln(name, &wat(LOOP), &with(&["--fuel", "100000"]));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains("fuel exhausted"), "{name}: {stderr}");

        let out = kiln(name, &wat(GROW), &with(&["--memory", "1048576"]));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains("unreachable"), "{name}: {stderr}");

        let out = kiln(name, &wat(GROW), &options);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{name}, no limit: {stderr}");
    }
}

/// `--component <path>` reads like an option with a value, so a limit after it
/// is meant for kiln. After a plain path it belongs to the guest (SR-128).
#[test]
fn a_limit_after_the_component_option_and_its_path_is_a_usage_error() {
    let path = std::env::temp_dir().join(format!("kiln_limits_order_{}.wasm", std::process::id()));
    fs::write(&path, wat::parse_str(fused("")).unwrap()).unwrap();
    let path_arg = path.to_str().unwrap();
    for (args, status) in [
        (vec!["--component", path_arg, "--fuel", "100000"], 2),
        (vec!["--component", path_arg, "x", "--memory=1048576"], 2),
        (vec!["--component", path_arg, "--fuel=1"], 2),
        (vec!["--component", path_arg, "--fuels", "x"], 0),
        (vec!["--component", "--wasi", path_arg, "--fuel", "x"], 0),
        (vec![path_arg, "--memory", "x"], 0),
    ] {
        let out = Command::new(KILN).args(&args).env_remove("RUST_LOG").output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(status), "{args:?}: {stderr}");
        if status == 2 {
            assert!(
                stderr.contains("limits before --component"),
                "{args:?}: {stderr}"
            );
        }
    }
    let _ = fs::remove_file(&path);
}
