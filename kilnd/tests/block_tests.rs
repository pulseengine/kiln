//! Blocks with parameters and several results, and table items made of several
//! instructions, run as the type check sees them.
#![cfg(feature = "std")]

use std::{path::PathBuf, process::Command};

#[path = "../../kiln-runtime/tests/branch_modules/mod.rs"]
mod branch_modules;

/// Runs the export `f` of `wat` on the kiln binary and expects one i32.
fn expect(name: &str, wat: &str, value: i32) {
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("block-{name}.wasm"));
    std::fs::write(&file, wat::parse_str(wat).expect("test module encodes")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kiln"))
        .args(["--function", "f"])
        .arg(&file)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.trim_end().ends_with(&format!("i32 {value}")),
        "{name}: expected {value}\n{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A local variable of a type kiln has no value for is refused at load, also
/// in a function that is never called. Without the refusal it got no place, and
/// the last local variable was missing.
#[test]
fn a_local_variable_kiln_cannot_hold_is_refused_at_load() {
    for ty in ["nullref", "nullexternref", "nullexnref"] {
        for (place, wat) in [
            (
                "called",
                format!(
                    r#"(module (func (export "f") (result i32) (local {ty} i32)
                      i32.const 7 local.set 1 local.get 1))"#
                ),
            ),
            (
                "not-called",
                format!(
                    r#"(module (func (local {ty}))
                      (func (export "f") (result i32) i32.const 7))"#
                ),
            ),
        ] {
            let file =
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("local-{ty}-{place}.wasm"));
            std::fs::write(&file, wat::parse_str(wat).expect("test module encodes")).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_kiln"))
                .args(["--function", "f"])
                .arg(&file)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                !output.status.success() && stderr.contains("local variable has a type"),
                "{ty}, {place}: {}{stderr}",
                String::from_utf8_lossy(&output.stdout)
            );
        }
    }
}

/// `f` has `body`, and `$b` is type number `index`.
fn module(index: usize, block_type: &str, body: &str) -> String {
    format!(
        r#"(module {} (type $b (func {block_type}))
          (func (export "f") (result i32) (local $n i32) {body}))"#,
        "(type (func))".repeat(index)
    )
}

/// A block's type number is not a code for a simple block type: 64 is not
/// "empty" and 127 is not i32. Each block leaves 1 2 3 above a 9.
#[test]
fn a_block_keeps_the_results_of_its_type_whatever_its_number() {
    for index in 0..140 {
        for (block, end) in [
            ("block", "end"),
            ("i32.const 1 if", "else unreachable end"),
            ("try_table", "end"),
        ] {
            let body = format!(
                "i32.const 1000 {block} $l (type $b) i32.const 9
                 i32.const 1 i32.const 2 i32.const 3 br $l {end}
                 i32.add i32.add i32.add"
            );
            let wat = module(index, "(result i32 i32 i32)", &body);
            expect("number", &wat, 1006);
        }
    }
}

/// Every kind of branch takes along what its target asks for, and leaves nothing
/// else behind.
#[test]
fn every_branch_keeps_the_values_of_its_target() {
    for (index, (name, wat, value)) in branch_modules::all().iter().enumerate() {
        println!("{index}: {name}");
        expect(&format!("branch-{index}"), wat, *value);
    }
}

/// A branch to a loop takes the loop's parameters along, and nothing else.
#[test]
fn a_loop_keeps_the_parameters_of_its_type_whatever_its_number() {
    for index in [0, 64, 105, 111, 115, 127, 128] {
        let body = "i32.const 1000 i32.const 1 i32.const 2
            loop $l (type $b)
              i32.add local.get $n i32.add
              local.get $n i32.const 1 i32.add local.tee $n i32.const 4 i32.lt_s
              if (param i32) (result i32) i32.const 9 i32.const 5 i32.const 6 br $l end
            end i32.add";
        // Rounds 1 to 3 start again with 5 6, the last one adds 3
        let wat = module(index, "(param i32 i32) (result i32)", body);
        expect("loop", &wat, 1014);
    }
}

/// An item of a table's list can go on after a leading null or function
/// reference: the entry is the struct around it, with its number.
#[test]
fn a_table_item_is_evaluated_to_its_end() {
    for (name, item) in [
        ("null", "ref.null $f i32.const 7 struct.new $s"),
        ("func", "ref.func $g i32.const 7 struct.new $s"),
    ] {
        let wat = format!(
            r#"(module
              (type $f (func (result i32)))
              (type $s (struct (field (ref null $f)) (field i32)))
              (table 1 (ref null $s))
              (elem (i32.const 0) (ref null $s) (item {item}))
              (func $g (type $f) i32.const 1)
              (func (export "f") (type $f)
                (struct.get $s 1 (table.get 0 (i32.const 0)))))"#
        );
        expect(name, &wat, 7);
    }
}

/// The comparison with the type check does not refuse a valid initial value.
/// It guards the comparison only: kiln read this value correctly before it.
#[test]
fn a_global_starts_with_its_initial_value() {
    let wat = r#"(module
      (type $f (func (result i32)))
      (global $r (ref $f) (ref.func $g))
      (func $g (type $f) i32.const 7)
      (func (export "f") (type $f) global.get $r call_ref $f))"#;
    expect("global", wat, 7);
}
