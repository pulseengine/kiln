//! The interpreter's stack height against the one the type check works out,
//! before every instruction that runs.

use std::{cell::RefCell, sync::Arc, vec::Vec};

use kiln_foundation::values::Value;
use wasmparser::{
    FuncValidatorAllocations, Operator, Parser, ValidPayload, Validator, WasmFeatures,
};

use super::StacklessEngine;
use crate::{module::Module, module_instance::ModuleInstance};

#[path = "../../tests/branch_modules/mod.rs"]
mod branch_modules;

thread_local! {
    /// Function, instruction and stack height, in the order they ran
    pub(super) static SEEN: RefCell<Vec<(usize, usize, usize)>> = const { RefCell::new(Vec::new()) };
}

/// The height before each instruction of each function. For an `end` it is the
/// height after it, which is the same: a branch can land on an `end` that the
/// check cannot reach from above.
fn checked_heights(binary: &[u8]) -> Vec<Vec<usize>> {
    let mut validator = Validator::new_with_features(WasmFeatures::WASM3);
    let mut functions = Vec::new();
    for payload in Parser::new(0).parse_all(binary) {
        if let ValidPayload::Func(function, body) = validator.payload(&payload.unwrap()).unwrap() {
            let mut check = function.into_validator(FuncValidatorAllocations::default());
            check.read_locals(&mut body.get_binary_reader()).unwrap();
            let mut heights = Vec::new();
            let mut operators = body.get_operators_reader().unwrap();
            while !operators.eof() {
                let (operator, offset) = operators.read_with_offset().unwrap();
                let before = check.operand_stack_height();
                check.op(offset, &operator).unwrap();
                let height = match operator {
                    Operator::End => check.operand_stack_height(),
                    _ => before,
                };
                heights.push(height as usize);
            }
            functions.push(heights);
        }
    }
    functions
}

// rivet: verifies SR-7
#[test]
fn the_stack_is_as_high_as_the_type_check_says() {
    let mut compared = 0;
    for (name, wat, value) in branch_modules::all() {
        let binary = wat::parse_str(&wat).unwrap();
        let checked = checked_heights(&binary);
        let decoded = kiln_decoder::decoder::decode_module(&binary).unwrap();
        let module = Arc::from(Module::from_kiln_module(&decoded).unwrap());
        let mut engine = StacklessEngine::new();
        let id = engine
            .set_current_module(Arc::new(ModuleInstance::new(module, 0).unwrap()))
            .unwrap();
        SEEN.with_borrow_mut(Vec::clear);
        // The exported function comes after $throw and $g
        let result = engine.execute(id, 2, Vec::new());
        for (function, pc, height) in SEEN.take() {
            assert_eq!(
                height, checked[function][pc],
                "{name}: function {function}, instruction {pc}"
            );
            compared += 1;
        }
        assert_eq!(result.unwrap(), [Value::I32(value)], "{name}");
    }
    println!("{compared} heights the same");
    assert!(compared > 3000, "only {compared} compared");
}
