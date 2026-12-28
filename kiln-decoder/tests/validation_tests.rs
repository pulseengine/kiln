//! Every decoder entry point refuses a module that breaks the type rules.
#![cfg(feature = "std")]

use kiln_decoder::{
    component::{decode_component, decode_component_binary, decode_component_internal},
    decoder::decode_module,
    load_wasm_unified,
    streaming_decoder::{StreamingDecoder, decode_module_streaming},
};
use kiln_error::codes::VALIDATION_FAILURE;

const INVALID: &str = "(func (result i32) i64.const 1)";
const VALID: &str = "(func (result i32) i32.const 1)";

#[test]
fn an_invalid_module_is_refused_by_every_entry_point() {
    let invalid = wat::parse_str(format!("(module {INVALID})")).unwrap();
    let valid = wat::parse_str(format!("(module {VALID})")).unwrap();

    let code = Some(VALIDATION_FAILURE);
    assert_eq!(decode_module(&invalid).err().map(|e| e.code), code);
    assert_eq!(
        decode_module_streaming(&invalid).err().map(|e| e.code),
        code
    );
    assert_eq!(load_wasm_unified(&invalid).err().map(|e| e.code), code);

    assert!(decode_module(&valid).is_ok());
    assert!(decode_module_streaming(&valid).is_ok());
    assert!(load_wasm_unified(&valid).is_ok());
}

#[test]
fn an_invalid_component_is_refused_by_every_entry_point() {
    let invalid = wat::parse_str(format!("(component (core module {INVALID}))")).unwrap();
    let valid = wat::parse_str(format!("(component (core module {VALID}))")).unwrap();

    let code = Some(VALIDATION_FAILURE);
    assert_eq!(decode_component(&invalid).err().map(|e| e.code), code);
    assert_eq!(
        decode_component_binary(&invalid).err().map(|e| e.code),
        code
    );
    assert_eq!(
        decode_component_internal(&invalid).err().map(|e| e.code),
        code
    );
    assert_eq!(load_wasm_unified(&invalid).err().map(|e| e.code), code);

    assert!(decode_component(&valid).is_ok());
    assert!(load_wasm_unified(&valid).is_ok());
}

#[test]
fn an_invalid_module_in_a_nested_component_is_found() {
    let nested = |function| {
        let wat = format!("(component (component (core module {function})))");
        kiln_decoder::validate::check(&wat::parse_str(wat).unwrap())
    };
    let reason = nested(INVALID).unwrap_err().to_string();
    assert!(reason.contains("expected i32, found i64"), "{reason}");
    assert!(nested(VALID).is_ok());
}

/// A part that refers to its parent is not dropped from the result.
#[test]
fn a_nested_component_that_refers_to_its_parent_is_decoded() {
    let binary = wat::parse_str(
        "(component (type $t (func (result u32))) (component (alias outer 1 $t (type $u))))",
    )
    .unwrap();
    assert_eq!(decode_component(&binary).unwrap().components.len(), 1);
    assert_eq!(
        decode_component_binary(&binary).unwrap().components.len(),
        1
    );
}

/// The decoder that works section by section refuses it, too.
#[test]
fn the_section_by_section_decoder_checks_the_module() {
    let finish = |function| {
        let binary = wat::parse_str(format!("(module {function})")).unwrap();
        let mut decoder = StreamingDecoder::new(&binary).unwrap();
        decoder.decode_header().unwrap();
        while decoder.process_next_section().unwrap() {}
        decoder.finish().map(|_| ()).map_err(|e| e.code)
    };
    assert_eq!(finish(INVALID), Err(VALIDATION_FAILURE));
    assert_eq!(finish(VALID), Ok(()));
}

/// The scan for data-count instructions reads every offset as 64 bits.
#[test]
fn a_large_offset_is_decoded() {
    for instruction in [
        "(drop (memory.atomic.wait64 offset=18446744073709551608 (i64.const 0) (i64.const 0) (i64.const 0)))",
        "(drop (v128.load64_zero offset=18446744073709551608 (i64.const 0)))",
        "(drop (v128.load32_zero offset=18446744073709551608 (i64.const 0)))",
    ] {
        let wat = format!("(module (memory i64 1 1 shared) (func {instruction}))");
        assert!(
            decode_module(&wat::parse_str(wat).unwrap()).is_ok(),
            "{instruction}"
        );
    }
}
