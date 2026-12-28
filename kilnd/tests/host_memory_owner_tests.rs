//! A system call of a fused program must not touch another component's memory.
//!
//! meld marks an import with `$N` only if several components use it. Without a
//! mark and without `--import-map`, kiln cannot know whose memory is meant.
#![cfg(feature = "std")]

use std::{path::PathBuf, process::Command};

/// `memories`, then a program that prints 3 bytes from memory `own`, address 16.
/// The answer of the call goes to address 64. It traps if `check` is not 0.
fn run(name: &str, memories: &str, check: &str) -> (Option<i32>, String, String) {
    let wat = format!(
        r#"(module
    (import "wasi:cli/stdout@0.2.6" "get-stdout" (func $out (result i32)))
    (import "wasi:io/streams@0.2.6" "[method]output-stream.blocking-write-and-flush"
      (func $write (param i32 i32 i32 i32)))
    {memories}
    (func (export "_start")
      (call $write (call $out) (i32.const 16) (i32.const 3) (i32.const 64))
      (if {check} (then unreachable))))"#
    );
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("owner-{name}.wasm"));
    std::fs::write(&file, wat::parse_str(wat).expect("test module encodes")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .arg("--wasi")
        .arg(&file)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const TWO: &str = r#"(memory $other 1) (memory $own 1)
    (data (memory $other) (i32.const 16) "KEY") (data (memory $own) (i32.const 16) "hey")
    (data (memory $other) (i32.const 64) "\aa")"#;

// rivet: verifies SR-7
#[test]
fn a_call_with_an_unknown_owner_reads_no_memory() {
    let (code, stdout, stderr) = run("read", TWO, "(i32.const 0)");
    assert!(!stdout.contains("KEY"), "foreign memory printed: {stderr}");
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("--import-map"), "{stderr}");
}

/// Ends with a trap if the call changed the other component's memory.
// rivet: verifies SR-7
#[test]
fn a_call_with_an_unknown_owner_writes_no_memory() {
    let changed = "(i32.ne (i32.load8_u $other (i32.const 64)) (i32.const 0xaa))";
    let (_, _, stderr) = run("write", TWO, changed);
    assert!(!stderr.contains("unreachable"), "foreign memory written");
}

// rivet: verifies SR-7
#[test]
fn a_program_with_one_memory_prints() {
    let one = r#"(memory $own 1) (data (i32.const 16) "hey")"#;
    let (code, stdout, stderr) = run("one", one, "(i32.const 0)");
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout.trim_end(), "hey");
}
