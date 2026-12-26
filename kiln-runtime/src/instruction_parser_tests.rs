//! Tests for the instruction parser module
//!
//! This module tests the bytecode parsing functionality that converts
//! raw WebAssembly bytecode into typed instructions.

#[cfg(test)]
mod tests {
    use kiln_foundation::types::Instruction;

    use crate::instruction_parser::parse_instructions;

    #[test]
    fn test_parse_nop() {
        let bytecode = vec![0x01, 0x0B]; // nop + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        assert!(matches!(instructions.get(0).unwrap(), Instruction::Nop));
    }

    #[test]
    fn test_parse_unreachable() {
        let bytecode = vec![0x00, 0x0B]; // unreachable + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        assert!(matches!(
            instructions.get(0).unwrap(),
            Instruction::Unreachable
        ));
    }

    #[test]
    fn test_parse_i32_const() {
        // 127 in signed LEB128 requires 2 bytes: 0xFF 0x00
        // (single byte 0x7F = -1 in signed LEB128)
        let bytecode = vec![0x41, 0xFF, 0x00, 0x0B]; // i32.const 127 + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        match instructions.get(0).unwrap() {
            Instruction::I32Const(val) => assert_eq!(*val, 127),
            _ => panic!("Expected I32Const instruction"),
        }
    }

    #[test]
    fn test_parse_i64_const() {
        // 100 in signed LEB128 requires 2 bytes: 0xE4 0x00
        // (single byte 0x64 would be sign-extended to negative)
        let bytecode = vec![0x42, 0xE4, 0x00, 0x0B]; // i64.const 100 + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        match instructions.get(0).unwrap() {
            Instruction::I64Const(val) => assert_eq!(*val, 100),
            _ => panic!("Expected I64Const instruction"),
        }
    }

    #[test]
    fn test_parse_local_get() {
        let bytecode = vec![0x20, 0x02, 0x0B]; // local.get 2 + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        match instructions.get(0).unwrap() {
            Instruction::LocalGet(idx) => assert_eq!(*idx, 2),
            _ => panic!("Expected LocalGet instruction"),
        }
    }

    #[test]
    fn test_parse_local_set() {
        let bytecode = vec![0x21, 0x03, 0x0B]; // local.set 3 + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        match instructions.get(0).unwrap() {
            Instruction::LocalSet(idx) => assert_eq!(*idx, 3),
            _ => panic!("Expected LocalSet instruction"),
        }
    }

    #[test]
    fn test_parse_i32_add() {
        let bytecode = vec![0x6A, 0x0B]; // i32.add + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        assert!(matches!(instructions.get(0).unwrap(), Instruction::I32Add));
    }

    #[test]
    fn test_parse_return() {
        let bytecode = vec![0x0F, 0x0B]; // return + end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        assert!(matches!(instructions.get(0).unwrap(), Instruction::Return));
    }

    #[test]
    fn test_parse_end() {
        let bytecode = vec![0x0B]; // end
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 1);
        assert!(matches!(instructions.get(0).unwrap(), Instruction::End));
    }

    #[test]
    fn test_parse_unknown_opcode() {
        let bytecode = vec![0xFF]; // Invalid opcode
        let result = parse_instructions(&bytecode);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_empty_bytecode() {
        let bytecode = vec![];
        let result = parse_instructions(&bytecode);
        // Empty bytecode should fail since we need at least an End instruction
        assert!(result.is_err());
    }

    /// The type of a typed select takes as many bytes as its encoding says.
    #[test]
    fn test_parse_select_with_a_type_of_several_bytes() {
        for value_type in [
            vec![0x70],             // funcref
            vec![0x63, 0x70],       // (ref null func)
            vec![0x64, 0x0F],       // (ref 15); 0x0F alone is `return`
            vec![0x63, 0x80, 0x01], // (ref null 128)
        ] {
            let mut bytecode = vec![0x1C, 0x01];
            bytecode.extend(&value_type);
            bytecode.push(0x0B);
            let instructions = parse_instructions(&bytecode).unwrap();
            assert_eq!(instructions.len(), 2, "{value_type:02X?}");
            assert!(matches!(
                instructions.get(0).unwrap(),
                Instruction::SelectWithType(_)
            ));
        }
    }

    /// The memory of memory.init is a LEB128 number, not one byte.
    #[test]
    fn test_parse_memory_init_with_a_long_memory_index() {
        let bytecode = vec![0xFC, 0x08, 0x00, 0x81, 0x00, 0x0B];
        let instructions = parse_instructions(&bytecode).unwrap();
        assert_eq!(instructions.len(), 2);
        assert!(matches!(
            instructions.get(0).unwrap(),
            Instruction::MemoryInit(0, 1)
        ));
    }

    /// Every opcode, each with operands of one and of several bytes: the parser
    /// takes as many bytes as the type check, or refuses the instruction.
    #[cfg(feature = "std")]
    #[test]
    fn test_every_instruction_ends_where_the_type_check_says() {
        use std::collections::BTreeSet;

        use kiln_decoder::validate::InstructionStarts;

        use crate::instruction_parser::DIFFERENT_INSTRUCTIONS;

        let mut opcodes: Vec<Vec<u8>> = (0x00..=0xFA).map(|op| vec![op]).collect();
        for prefix in 0xFB..=0xFE {
            for sub in 0..0x200_u16 {
                opcodes.push(vec![prefix, (sub & 0x7F) as u8 | 0x80, (sub >> 7) as u8]);
            }
        }
        // Operands, repeated to be long enough for every instruction
        let operands: [&[u8]; 8] = [
            &[0x00],
            &[0x01],
            &[0x01, 0x70],
            &[0x01, 0x63, 0x0F],
            &[0x01, 0x64, 0x80, 0x01],
            &[0x81, 0x00],
            &[0x40, 0x81, 0x00],
            &[0x63, 0x8F, 0x00],
        ];
        let (mut same, mut refused) = (0, BTreeSet::new());
        for opcode in &opcodes {
            for (operand, length) in operands.iter().flat_map(|o| (0..24).map(move |n| (o, n))) {
                let mut code = opcode.clone();
                code.extend(operand.iter().cycle().take(length));
                code.push(0x0B);
                // Only what the type check reads as one instruction and `end`
                let mut starts = InstructionStarts::new(&code);
                if !matches!(starts.next_start(), Ok(Some(0)))
                    || !matches!(starts.next_start(), Ok(Some(end)) if end == code.len() - 1)
                {
                    continue;
                }
                match parse_instructions(&code) {
                    Ok(instructions) => {
                        assert_eq!(instructions.len(), 2, "{code:02X?}");
                        same += 1;
                    },
                    Err(error) => {
                        assert_ne!(error.message, DIFFERENT_INSTRUCTIONS, "{code:02X?}");
                        refused.insert(opcode.clone());
                    },
                }
            }
        }
        println!("{same} the same, refused: {refused:02X?}");
        assert!(same > 1000, "only {same} compared");
    }
}
