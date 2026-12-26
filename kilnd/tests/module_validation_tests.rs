//! A module that breaks the type rules is refused at load: not
//! one of its instructions runs.
#![cfg(feature = "std")]

use std::{path::PathBuf, process::Command};

/// Runs `wat` on the kiln binary, calling `function` if one is given.
fn run(name: &str, function: Option<&str>, wat: &str) -> (bool, String) {
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("validation-{name}.wasm"));
    std::fs::write(&file, wat::parse_str(wat).expect("test module encodes")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kiln"));
    if let Some(function) = function {
        command.args(["--function", function]);
    }
    let output = command.arg(&file).output().unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn refused(name: &str, function: Option<&str>, wat: &str) {
    let (ran, stderr) = run(name, function, wat);
    assert!(!ran, "{name} ran");
    assert!(stderr.contains("not valid WebAssembly"), "{name}: {stderr}");
}

#[test]
fn an_invalid_function_is_refused() {
    refused(
        "result",
        Some("f"),
        r#"(module (func (export "f") (result i32) i64.const 1))"#,
    );
    refused(
        "stack",
        Some("f"),
        r#"(module (func (export "f") i32.add drop))"#,
    );
    refused(
        "local",
        Some("f"),
        r#"(module (func (export "f") (local i32) (local.set 0 (f64.const 1))))"#,
    );
}

/// The broken function is never called.
#[test]
fn an_invalid_function_nobody_calls_is_refused() {
    refused(
        "uncalled",
        Some("f"),
        r#"(module (func (export "f")) (func (result i32) f32.const 1))"#,
    );
}

#[test]
fn an_invalid_module_without_functions_is_refused() {
    refused("global", None, "(module (global i32 (i64.const 1)))");
}

#[test]
fn a_valid_module_runs() {
    let (ran, stderr) = run(
        "valid",
        Some("f"),
        r#"(module (func (export "f") (result i32) i32.const 1))"#,
    );
    assert!(ran, "{stderr}");
}

/// The operand of a typed `select` can take several bytes. kiln must not run
/// the later ones as instructions the type check never saw. $store writes 42
/// after such a select; `f` traps if the store did not happen.
#[test]
fn a_typed_select_runs_as_it_was_checked() {
    for index in 0..34 {
        for null in ["null ", ""] {
            let types = "(type (func))".repeat(34);
            let module = format!(
                r#"(module {types}
                  (func $g (type {index}))
                  (elem declare func $g)
                  (memory 1)
                  (func $store
                    (drop (select (result (ref {null}{index}))
                      (ref.func $g) (ref.func $g) (i32.const 1)))
                    (i32.store (i32.const 0) (i32.const 42)))
                  (func (export "f")
                    (call $store)
                    (if (i32.ne (i32.load (i32.const 0)) (i32.const 42))
                      (then unreachable))))"#
            );
            let (ran, stderr) = run("select", Some("f"), &module);
            assert!(ran, "(ref {null}{index}): {stderr}");
        }
    }
}
