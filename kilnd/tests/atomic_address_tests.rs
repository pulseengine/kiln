//! Addresses of atomic instructions (FR-ATOMICS): address plus offset is not
//! cut to 32 bits, and a 64-bit memory takes 64-bit addresses.

use std::{path::Path, process::Command};

/// Runs `body` as a function on one page of memory that holds 42 at address 0
/// and at address 16. `index` is the type of the memory's addresses.
fn run(name: &str, index: &str, body: &str) -> Result<(), String> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("atomic_{name}.wasm"));
    let wasm = wat::parse_str(format!(
        r#"(module (memory {index} 1 1 shared)
             (data ({index}.const 0) "\2a") (data ({index}.const 16) "\2a")
             (func (export "f") {body}))"#
    ))
    .expect("module");
    run_file(&path, wasm)
}

/// Runs the function `f` of `wasm`, written to `path`.
fn run_file(path: &Path, wasm: Vec<u8>) -> Result<(), String> {
    std::fs::write(path, wasm).expect("write");
    let out = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .args(["--function", "f"])
        .arg(path)
        .output()
        .expect("kiln runs");
    if out.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Every atomic instruction that takes an address: name, type of the value it
/// takes, number of such values, and whether it returns something.
fn instructions() -> Vec<(String, &'static str, usize, bool)> {
    let mut all = vec![("memory.atomic.notify".to_string(), "i32", 1, true)];
    for ty in ["i32", "i64"] {
        let narrow: &[&str] = if ty == "i32" { &["8", "16"] } else { &["8", "16", "32"] };
        all.push((format!("{ty}.atomic.load"), ty, 0, true));
        all.push((format!("{ty}.atomic.store"), ty, 1, false));
        for n in narrow {
            all.push((format!("{ty}.atomic.load{n}_u"), ty, 0, true));
            all.push((format!("{ty}.atomic.store{n}"), ty, 1, false));
        }
        for op in ["add", "sub", "and", "or", "xor", "xchg", "cmpxchg"] {
            let values = if op == "cmpxchg" { 2 } else { 1 };
            all.push((format!("{ty}.atomic.rmw.{op}"), ty, values, true));
            for n in narrow {
                all.push((format!("{ty}.atomic.rmw{n}.{op}_u"), ty, values, true));
            }
        }
    }
    assert_eq!(all.len(), 64);
    all
}

/// The instruction with address `at` and offset 16, all values 0.
fn call(instruction: &(String, &str, usize, bool), index: &str, at: &str) -> String {
    let (name, ty, values, returns) = instruction;
    let values = format!("({ty}.const 0)").repeat(*values);
    let call = format!("({name} offset=16 ({index}.const {at}) {values})");
    if *returns { format!("(drop {call})") } else { call }
}

/// The two waits, which take a timeout as well.
fn waits(index: &str, at: &str) -> [String; 2] {
    ["32", "64"].map(|bits| {
        format!("(drop (memory.atomic.wait{bits} offset=16 ({index}.const {at}) (i{bits}.const 0) (i64.const 0)))")
    })
}

#[test]
fn an_atomic_address_past_the_end_traps() {
    for (index, at) in [("i32", "0xfffffff0"), ("i64", "0xfffffff0"), ("i64", "-16")] {
        let calls = instructions().iter().map(|i| call(i, index, at)).collect::<Vec<_>>();
        for body in calls.into_iter().chain(waits(index, at)) {
            let error = run("past", index, &body).expect_err(&body);
            assert!(
                error.contains("out of bounds memory access"),
                "{body}: {error}"
            );
        }
    }
}

/// The same instructions are accepted at address 16.
#[test]
fn an_atomic_address_in_bounds_passes() {
    for index in ["i32", "i64"] {
        let calls = instructions().iter().map(|i| call(i, index, "0")).collect::<Vec<_>>();
        for body in calls.into_iter().chain(waits(index, "0")) {
            assert_eq!(run("in", index, &body), Ok(()), "{body}");
        }
    }
}

/// One wait at address 0, which holds 0. The program must see `wanted`.
fn wait(name: &str, shared: &str, bits: &str, expected: &str, timeout: &str) -> Result<(), String> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("wait_{name}{bits}.wasm"));
    let wasm = wat::parse_str(format!(
        r#"(module (memory 1 1 {shared}) (func (export "f")
             (if (i32.ne (i32.const {wanted}) (memory.atomic.wait{bits}
                 (i32.const 0) (i{bits}.const {expected}) (i64.const {timeout})))
               (then unreachable))))"#,
        wanted = if expected == "0" { 2 } else { 1 },
    ))
    .expect("module");
    run_file(&path, wasm)
}

#[test]
fn a_wait_on_unshared_memory_traps() {
    for bits in ["32", "64"] {
        for (expected, timeout) in [("0", "0"), ("0", "-1"), ("7", "0")] {
            let error = wait("unshared", "", bits, expected, timeout).expect_err(bits);
            assert!(error.contains("expected shared memory"), "{error}");
        }
        assert_eq!(wait("shared", "shared", bits, "0", "0"), Ok(()));
        assert_eq!(wait("shared", "shared", bits, "7", "-1"), Ok(()));
    }
}

/// kiln runs one thread at a time, so nobody could end this wait. "Timed out"
/// would be wrong: there is no time limit.
#[test]
fn a_wait_that_nobody_can_end_traps() {
    for bits in ["32", "64"] {
        let error = wait("forever", "shared", bits, "0", "-1").expect_err(bits);
        assert!(error.contains("wait would never end"), "{error}");
    }
}

#[test]
fn atomics_read_and_write_a_64_bit_memory() {
    let expect = |value: &str, wanted: u32| {
        format!("(if (i32.ne {value} (i32.const {wanted})) (then unreachable))")
    };
    for index in ["i32", "i64"] {
        let at = format!("({index}.const 16)");
        let body = [
            expect(&format!("(i32.atomic.load {at})"), 42),
            format!("(i32.atomic.store {at} (i32.const 7))"),
            expect(&format!("(i32.load {at})"), 7),
            expect(&format!("(i32.atomic.rmw.add {at} (i32.const 1))"), 7),
            expect(&format!("(i32.load {at})"), 8),
            expect(
                &format!("(i32.atomic.rmw.cmpxchg {at} (i32.const 8) (i32.const 9))"),
                8,
            ),
            expect(&format!("(i32.load {at})"), 9),
        ]
        .concat();
        assert_eq!(run("values", index, &body), Ok(()), "{index}");
    }
}
