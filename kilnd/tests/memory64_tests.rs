//! A 64-bit memory: `memory.grow` takes 64-bit page counts, and the vector
//! instructions take 64-bit addresses.

use std::{path::Path, process::Command};

/// Runs the function `f` of the module `wat`. It fails if `f` traps.
fn run(name: &str, wat: &str) -> Result<(), String> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("memory64_{name}.wasm"));
    std::fs::write(&path, wat::parse_str(wat).expect("module")).expect("write");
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

/// 2^32 + 1 pages were cut to 1 page, and the memory grew by it.
#[test]
fn growing_by_more_than_32_bits_of_pages_fails() {
    let grow = r#"(module (memory i64 1 5) (func (export "f")
        (if (i64.ne (memory.grow (i64.const 4294967297)) (i64.const -1)) (then unreachable))
        (if (i64.ne (memory.size) (i64.const 1)) (then unreachable))
        (if (i64.ne (memory.grow (i64.const 2)) (i64.const 1)) (then unreachable))
        (if (i64.ne (memory.size) (i64.const 3)) (then unreachable))))"#;
    assert_eq!(run("grow", grow), Ok(()));
}

/// Name, bytes accessed, and whether it takes a lane number.
const LOADS: [(&str, u32, bool); 17] = [
    ("load", 16, false),
    ("load8x8_s", 8, false),
    ("load8x8_u", 8, false),
    ("load16x4_s", 8, false),
    ("load16x4_u", 8, false),
    ("load32x2_s", 8, false),
    ("load32x2_u", 8, false),
    ("load8_splat", 1, false),
    ("load16_splat", 2, false),
    ("load32_splat", 4, false),
    ("load64_splat", 8, false),
    ("load32_zero", 4, false),
    ("load64_zero", 8, false),
    ("load8_lane", 1, true),
    ("load16_lane", 2, true),
    ("load32_lane", 4, true),
    ("load64_lane", 8, true),
];
const STORES: [(&str, u32, bool); 5] = [
    ("store", 16, false),
    ("store8_lane", 1, true),
    ("store16_lane", 2, true),
    ("store32_lane", 4, true),
    ("store64_lane", 8, true),
];

/// Every vector load and store at 32 and at 64 bits: the last place that fits
/// works, one byte further traps, and so does an address of 2^32.
#[test]
fn vector_loads_and_stores_take_the_memory_s_addresses() {
    let zero = "(v128.const i64x2 0 0)";
    for (index, high) in [("i32", None), ("i64", Some("4294967296"))] {
        for (is_store, all) in [(false, &LOADS[..]), (true, &STORES[..])] {
            for &(name, bytes, lane) in all {
                let run_at = |case: &str, at: &str| {
                    let lane_number = if lane { " 0" } else { "" };
                    let value = if lane || is_store { zero } else { "" };
                    let access = format!("(v128.{name}{lane_number} ({index}.const {at}) {value})");
                    let body = if is_store { access } else { format!("(drop {access})") };
                    let wat = format!(r#"(module (memory {index} 1) (func (export "f") {body}))"#);
                    run(&format!("{index}_{name}_{case}"), &wat)
                };
                let last = 65536 - bytes;
                assert_eq!(run_at("last", &last.to_string()), Ok(()), "{index} {name}");
                for (case, at) in [
                    ("past", Some((last + 1).to_string())),
                    ("high", high.map(String::from)),
                ] {
                    let Some(at) = at else { continue };
                    let error = run_at(case, &at).expect_err(name);
                    assert!(
                        error.contains("out of bounds"),
                        "{index} {name} {case}: {error}"
                    );
                }
            }
        }
    }
}

/// The vector instructions reach the bytes at the address, plus the offset.
#[test]
fn a_vector_load_reads_what_a_store_wrote() {
    let wat = r#"(module (memory i64 1) (func (export "f")
        (v128.store offset=16 (i64.const 32) (v128.const i64x2 42 7))
        (if (i64.ne (i64.load (i64.const 48)) (i64.const 42)) (then unreachable))
        (if (i64.ne (i64x2.extract_lane 1 (v128.load offset=8 (i64.const 40))) (i64.const 7))
          (then unreachable))))"#;
    assert_eq!(run("roundtrip", wat), Ok(()));
}
