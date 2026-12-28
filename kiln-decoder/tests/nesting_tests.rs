//! Deeply nested components and types don't overflow the stack.
#![cfg(feature = "std")]

use kiln_decoder::component::decode_component;

const HEADER: [u8; 8] = [0, 0x61, 0x73, 0x6d, 0x0d, 0, 1, 0];

/// Decodes with the stack a main thread has; a test thread has a quarter of it.
/// Gives the number of types found, or the error.
fn types(binary: Vec<u8>) -> Result<usize, String> {
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(move || decode_component(&binary).map(|c| c.types.len()).map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap()
}

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while n >= 0x80 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

/// A component inside a component, `depth` times.
fn nested(depth: usize) -> Vec<u8> {
    let mut component = HEADER.to_vec();
    for _ in 0..depth {
        let mut outer = HEADER.to_vec();
        outer.push(4);
        outer.extend(leb(component.len()));
        outer.extend(component);
        component = outer;
    }
    component
}

// rivet: verifies SR-7
#[test]
fn deeply_nested_components_are_refused() {
    for depth in [33, 5_000, 40_000] {
        let error = types(nested(depth)).unwrap_err();
        assert!(error.contains("nested too deeply"), "{depth}: {error}");
    }
    assert_eq!(types(nested(32)), Ok(0));
}

/// A component with one type: `open` repeated `depth` times around `inner`.
fn nested_type(open: &[u8], depth: usize, inner: &[u8]) -> Vec<u8> {
    let mut section = vec![1];
    for _ in 0..depth {
        section.extend(open);
    }
    section.extend(inner);
    let mut component = HEADER.to_vec();
    component.push(7);
    component.extend(leb(section.len()));
    component.extend(section);
    component
}

/// The decoder leaves out a type section it cannot read, so types over the limit
/// lead to an error or are missing.
// rivet: verifies SR-7
#[test]
fn deeply_nested_types_are_not_decoded() {
    let instance = |depth| nested_type(&[0x42, 1, 1], depth, &[0x42, 0]);
    let list = |depth| nested_type(&[0x70], depth, &[0x7f]);
    for depth in [33, 5_000, 200_000] {
        assert_eq!(types(instance(depth)).unwrap_or(0), 0, "instance {depth}");
        assert_eq!(types(list(depth)).unwrap_or(0), 0, "list {depth}");
    }
    assert_eq!(types(instance(32)), Ok(1));
    // A list written inside a list is not valid, one alone is.
    assert_eq!(types(list(1)), Ok(1));
}
