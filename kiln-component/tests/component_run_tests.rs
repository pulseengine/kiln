//! How a component ends: with the result of its `run`, or with the error of the
//! part that did not start. The kiln program refuses unfused components; these
//! tests are for programs that use this library.
#![cfg(all(feature = "std", feature = "kiln-execution"))]

use kiln_component::components::component_instantiation::ComponentInstance;
use serial_test::serial;

/// How a component ended.
struct End {
    /// The guest's own status, or `None` for a failure.
    status: Option<u8>,
    error: String,
    failed_part: Vec<String>,
}

fn run(wat: &str) -> End {
    let bytes = wat::parse_str(wat).expect("test component encodes");
    let mut parsed = Box::new(kiln_decoder::component::decode_component(&bytes).unwrap());
    let mut failed_part = Vec::new();
    let result = ComponentInstance::from_parsed_naming_failed_part(
        0,
        &mut parsed,
        None,
        None,
        &mut failed_part,
    )
    .and_then(|mut instance| instance.call_function("wasi:cli/run@0.2.6", &[], None));
    let (status, error) = match result {
        Ok(_) => (Some(0), String::new()),
        Err(e) => (e.guest_exit_status(), e.to_string()),
    };
    End {
        status,
        error,
        failed_part,
    }
}

const RUN: &str = r#"(core module $M (func (export "run") (result i32) i32.const 0))
    (core instance $m (instantiate $M))
    (func $run (result (result)) (canon lift (core func $m "run")))
    (instance $i (export "run" (func $run)))
    (export "wasi:cli/run@0.2.6" (instance $i))"#;

/// `ok` is status 0, `err` is status 1 without a failure, a trap is a failure.
// rivet: verifies SR-116
#[test]
#[serial]
fn a_component_ends_with_the_result_of_run() {
    for name in ["run", "entry", "wasi:cli/run@0.2.6#run"] {
        for (body, status) in [
            ("i32.const 0", Some(0)),
            ("i32.const 1", Some(1)),
            ("unreachable", None),
            ("i32.const 2", None),
        ] {
            let end = run(&format!(
                r#"(component
    (core module $M (func (export "{name}") (result i32) {body}))
    (core instance $m (instantiate $M))
    (alias core export $m "{name}" (core func $core_run))
    (func $run (result (result)) (canon lift (core func $core_run)))
    (instance $i (export "run" (func $run)))
    (export "wasi:cli/run@0.2.6" (instance $i)))"#
            ));
            assert_eq!(end.status, status, "{name}, {body}: {}", end.error);
        }
    }
}

/// Here `run` is re-exported by a nested component and lifts `_start`.
// rivet: verifies SR-116
#[test]
#[serial]
fn a_nested_component_ends_with_the_result_of_start() {
    for (body, status) in [("i32.const 0", 0), ("i32.const 1", 1)] {
        let end = run(&format!(
            r#"(component
    (core module $M (func (export "_start") (result i32) {body}))
    (core instance $m (instantiate $M))
    (func $r (result (result)) (canon lift (core func $m "_start")))
    (component $S (import "r" (func $r (result (result)))) (export "run" (func $r)))
    (instance $i (instantiate $S (with "r" (func $r))))
    (export "wasi:cli/run@0.2.6" (instance $i)))"#
        ));
        assert_eq!(end.status, Some(status), "{body}: {}", end.error);
    }
}

/// Every core module has to load and start, also when another provides `run`.
// rivet: verifies SR-116
#[test]
#[serial]
fn a_core_module_that_does_not_start_ends_the_component() {
    for (module, reason) in [
        ("(func $s) (start $s)", None),
        ("(func $s unreachable) (start $s)", Some("unreachable")),
        // 32 pages, and a limit of 1 MiB in the module's own section
        (
            r#"(memory 32) (@custom "kiln.resource_limits"
              "\01\00\00\00\00\01\00\00\10\00\00\00\00\00\00\00\00\00\00\00\00\00\00")"#,
            Some("exceed the host memory cap"),
        ),
        (
            r#"(@custom "kiln.resource_limits" "\01")"#,
            Some("Resource limits data too short"),
        ),
    ] {
        let end = run(&format!(
            "(component (core module $A {module}) (core instance $a (instantiate $A)) {RUN})"
        ));
        let (status, part) = match reason {
            None => (Some(0), vec![]),
            Some(_) => (None, vec!["core module 0".to_string()]),
        };
        assert_eq!(end.status, status, "{module}: {}", end.error);
        assert!(end.error.contains(reason.unwrap_or("")), "{}", end.error);
        assert_eq!(end.failed_part, part, "{module}");
    }
}

/// The same holds one level down.
// rivet: verifies SR-116
#[test]
#[serial]
fn a_nested_component_that_does_not_start_ends_the_component() {
    for (body, status) in [("", Some(0)), ("unreachable", None)] {
        let end = run(&format!(
            "(component
    (component $N (core module $A (func $s {body}) (start $s))
      (core instance $a (instantiate $A)))
    (instance $n (instantiate $N)) {RUN})"
        ));
        assert_eq!(end.status, status, "{}", end.error);
        if status.is_none() {
            assert_eq!(
                end.failed_part.join(", "),
                "nested component 0, core module 0"
            );
            assert!(end.error.contains("unreachable"), "{}", end.error);
        }
    }
}

/// A component around one importing module `body`; it gets a memory and a global.
fn linked(body: &str) -> String {
    format!(
        r#"(component
    (core module $A (memory (export "m") 3) (global (export "g") i32 (i32.const 42)))
    (core instance $a (instantiate $A))
    (alias core export $a "m" (core memory $m))
    (alias core export $a "g" (core global $g))
    (core instance $x (export "m" (memory $m)) (export "g" (global $g)))
    (core module $M {body} (func (export "run") (result i32) i32.const 0))
    (core instance $m (instantiate $M (with "a" (instance $x))))
    (func $run (result (result)) (canon lift (core func $m "run")))
    (instance $i (export "run" (func $run)))
    (export "wasi:cli/run@0.2.6" (instance $i)))"#
    )
}

/// kiln would calculate wrongly with these two.
// rivet: verifies SR-7
#[test]
#[serial]
fn a_module_with_its_own_part_beside_an_imported_one_is_refused() {
    for body in [
        r#"(import "a" "m" (memory 1)) (memory 1)"#,
        r#"(import "a" "g" (global $g i32)) (global i32 (global.get $g))"#,
    ] {
        let end = run(&linked(body));
        assert_eq!(end.status, None, "{body}");
        assert!(
            end.error.contains("fuse the component with meld first"),
            "{}",
            end.error
        );
        assert_eq!(end.failed_part, ["core module 1"], "{body}");
    }
}

// rivet: verifies SR-7
#[test]
#[serial]
fn components_without_these_shapes_run() {
    for body in [
        "(memory 1) (global i32 (i32.const 5))",
        r#"(import "a" "m" (memory 1)) (import "a" "g" (global i32))"#,
        r#"(import "a" "g" (global i32)) (global i32 (i32.const 5))"#,
        r#"(import "a" "g" (global i32)) (global $o i32 (i32.const 5)) (global i32 (global.get $o))"#,
        r#"(import "a" "g" (global i32)) (memory 1)"#,
    ] {
        let end = run(&linked(body));
        assert_eq!(end.status, Some(0), "{body}: {}", end.error);
    }
}
