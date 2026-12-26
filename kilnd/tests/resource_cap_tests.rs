//! Resource-cap enforcement tests for the kilnd `--memory` cap (SR-46/47/48).
//!
//! These lock in the pre-allocation limits gate: declared memory AND table
//! minimums are validated against the cap BEFORE any eager allocation, the
//! TOTAL across ALL memories/tables is bounded (not just index 0), and peak
//! memory reporting sums ALL memories.
//!
//! Bug repros (issues #436, #439, #440):
//! - #439 (SR-47): the table cap was dead code — `(table N funcref)` with an
//!   oversized min ran to completion (measured 3.02 GB RSS, exit 0).
//! - #440 (SR-48): only memory index 0 was capped/rejected/reported — an
//!   oversized min on memory index 1 ran to exit 0 with a fabricated peak.
//! - #436 (SR-46): the declared-min reject ran post-instantiate, after the
//!   eager allocation had already been committed.

#![cfg(all(feature = "std", feature = "kiln-execution"))]

use kilnd::{KilndConfig, KilndEngine};

const WASM_PAGE: usize = 64 * 1024;

/// Build a KilndEngine for an inline WAT module under a `--memory` cap.
fn engine_for(wat_src: &str, max_memory: usize) -> KilndEngine {
    let wasm = wat::parse_str(wat_src).expect("test WAT must assemble");
    let mut config = KilndConfig::default();
    // KilndConfig::module_data is &'static [u8]; leak the test fixture.
    config.module_data = Some(Box::leak(wasm.into_boxed_slice()));
    config.max_memory = max_memory;
    KilndEngine::new(config).expect("KilndEngine construction must succeed")
}

/// SR-47 / #439: a declared table min whose host-side cost exceeds the
/// `--memory` cap must be rejected at load. Before the fix the table cap was
/// never wired (`set_runtime_max_elements` had zero live callers) and this
/// module executed to exit 0 while eagerly allocating the whole table.
#[test]
#[serial_test::serial]
fn table_min_over_cap_rejected_at_load() {
    let mut engine = engine_for(
        r#"(module (table 100000 funcref) (func (export "_start")))"#,
        WASM_PAGE,
    );
    assert!(
        engine.execute_module().is_err(),
        "table min of 100000 elements must be rejected under a 64 KiB --memory cap"
    );
}

/// SR-48 / #440: an oversized declared min on memory index 1 must be rejected.
/// Before the fix only `inst.memory(0)` was checked, so a multi-memory module
/// escaped the cap entirely (eager allocation, exit 0).
#[test]
#[serial_test::serial]
fn multi_memory_min_over_cap_rejected_at_load() {
    let mut engine = engine_for(
        r#"(module (memory 1) (memory 4) (func (export "_start")))"#,
        2 * WASM_PAGE,
    );
    assert!(
        engine.execute_module().is_err(),
        "total declared memory min (5 pages) must be rejected under a 2-page --memory cap \
         even when the oversized memory is index 1"
    );
}

/// SR-48 / #440: peak memory reporting must sum ALL memories, not just
/// index 0. Before the fix a `(memory 2) (memory 3)` module reported only
/// memory 0's peak.
#[test]
#[serial_test::serial]
fn multi_memory_peak_reporting_sums_all_memories() {
    let mut engine = engine_for(
        r#"(module (memory 2) (memory 3) (func (export "_start")))"#,
        10 * WASM_PAGE,
    );
    engine.execute_module().expect("within-cap multi-memory module must execute");
    let peak = engine.stats().peak_memory;
    assert!(
        peak >= 5 * WASM_PAGE,
        "peak memory must sum all memories (expected >= {} bytes for 2+3 pages, got {})",
        5 * WASM_PAGE,
        peak
    );
}

/// SR-43 regression guard (behaviour now provided by the SR-46 pre-allocation
/// gate): a single memory whose declared min exceeds the cap is still
/// rejected — the reject moved earlier, it did not get weaker.
#[test]
#[serial_test::serial]
fn single_memory_min_over_cap_still_rejected() {
    let mut engine = engine_for(
        r#"(module (memory 4) (func (export "_start")))"#,
        2 * WASM_PAGE,
    );
    assert!(
        engine.execute_module().is_err(),
        "declared memory min (4 pages) over a 2-page --memory cap must be rejected"
    );
}

/// Throws and catches `count` exceptions and drops the reference to each.
fn catching(count: u32) -> String {
    format!(
        r#"(module
      (tag $e (param i64 i64 i64))
      (func (export "_start") (local $i i32)
        loop $l
          local.get $i i32.const 1 i32.add local.set $i
          block $c (result exnref)
            try_table (catch_all_ref $c)
              i64.const 1 i64.const 1 i64.const 1 throw $e
            end
            unreachable
          end
          drop
          local.get $i i32.const {count} i32.lt_u br_if $l
        end))"#
    )
}

/// What the runtime keeps for caught exceptions counts against `--memory`, and
/// without a cap against a fixed limit; beyond it the program stops.
#[test]
#[serial_test::serial]
fn kept_exceptions_are_limited() {
    for (count, cap, runs) in [
        (1_000, 16 * WASM_PAGE, true),
        (100_000, 16 * WASM_PAGE, false),
        (100_000, 1024 * WASM_PAGE, true),
        (1_000_000, 0, false),
    ] {
        let result = engine_for(&catching(count), cap).execute_module();
        assert_eq!(
            result.is_ok(),
            runs,
            "{count} exceptions, cap {cap}: {result:?}"
        );
        if let Err(e) = result {
            assert!(e.to_string().contains("caught exceptions"), "{e}");
        }
    }
}

/// A limit kiln cannot read must not run the module without that limit: it is
/// a usage error (exit 2) that names the option and the value.
#[test]
fn unreadable_option_value_is_a_usage_error() {
    let path = std::env::temp_dir().join(format!("kiln-cap-value-{}.wasm", std::process::id()));
    let wasm = wat::parse_str(r#"(module (func (export "_start")))"#).unwrap();
    std::fs::write(&path, wasm).unwrap();
    let run = |option: &str, value: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_kiln"))
            .args([option, value])
            .arg(&path)
            .output()
            .unwrap()
    };
    let mut bad = vec![
        ("--fuel", "abc"),
        ("--fuel", "-1"),
        ("--fuel", "1.5"),
        ("--fuel", ""),
        ("--fuel", "99999999999999999999999"),
        ("--memory", "64k"),
        ("--memory", "-1"),
    ];
    let mut good = vec![("--fuel", "1000"), ("--memory", "1048576")];
    if cfg!(feature = "wasi") {
        bad.push(("--wasi-version", "preview9"));
        good.push(("--wasi-version", "preview2"));
    }
    let results: Vec<_> = bad.iter().map(|(o, v)| (o, v, run(o, v))).collect();
    let good: Vec<_> = good.iter().map(|(o, v)| run(o, v)).collect();
    drop(std::fs::remove_file(&path));
    for (option, value, out) in results {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{option} {value:?}: {stderr}");
        assert!(
            stderr.contains(&format!("invalid value '{value}' for {option}")),
            "{stderr}"
        );
    }
    for out in good {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
