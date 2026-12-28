//! The type check every module and component passes before a decoder returns it.
//!
//! The engine relies on it: an instruction takes its operands from the stack
//! without asking again whether they are there and of the right type. The
//! check is wasmparser's, and it cannot be switched off.

use kiln_error::{Error, ErrorCategory, Result, codes};
use wasmparser::{
    BinaryReader, BinaryReaderError, Operator, OperatorsReader, Parser, Payload, TypeRef,
    Validator, WasmFeatures,
};

/// The WebAssembly features a module may use: the finished proposals, and the
/// ones kiln runs before they are finished. Not custom descriptors: they relax
/// `br_on_cast`, so that modules which WebAssembly 3.0 calls invalid would pass.
const FEATURES: WasmFeatures = WasmFeatures::WASM3
    .union(WasmFeatures::THREADS)
    .union(WasmFeatures::CUSTOM_PAGE_SIZES)
    .union(WasmFeatures::WIDE_ARITHMETIC)
    .union(WasmFeatures::COMPONENT_MODEL)
    .union(WasmFeatures::CM_ASYNC);

/// Checks a core module or a component, with everything nested in it.
///
/// # Errors
///
/// Says which rule is broken, and at which byte.
pub fn check(binary: &[u8]) -> core::result::Result<(), BinaryReaderError> {
    Validator::new_with_features(FEATURES).validate_all(binary).map(|_| ())
}

/// [`check`] as the loaders use it, with an error that has no detail.
pub(crate) fn validate(binary: &[u8]) -> Result<()> {
    check(binary).map_err(|_| {
        // A second look, only for the message: is it valid with a proposal kiln lacks?
        let all = Validator::new_with_features(WasmFeatures::all()).validate_all(binary);
        Error::new(
            ErrorCategory::Validation,
            codes::VALIDATION_FAILURE,
            if all.is_ok() {
                "uses a WebAssembly feature that kiln does not support"
            } else {
                "not valid WebAssembly"
            },
        )
    })
}

/// Refuses a core module of a component that kiln would calculate wrongly.
///
/// Beside an imported memory, an own memory has size 0. An own global whose
/// initial value uses an imported global starts with 0 in its place.
///
/// # Errors
///
/// The module has one of the two shapes, or cannot be read.
pub fn refuse_miscalculated(module: &[u8]) -> Result<()> {
    const REFUSED: Error = Error::component_linking_error(
        "own memory beside an imported one, or own global set from one: fuse the component with meld first",
    );
    let unreadable = |_| Error::parse_error("Core module cannot be read");
    let (mut memories, mut globals) = (0u32, 0u32);
    for payload in Parser::new(0).parse_all(module) {
        match payload.map_err(unreadable)? {
            Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    match import.map_err(unreadable)?.ty {
                        TypeRef::Memory(_) => memories += 1,
                        TypeRef::Global(_) => globals += 1,
                        _ => {},
                    }
                }
            },
            Payload::MemorySection(own) if memories > 0 && own.count() > 0 => return Err(REFUSED),
            Payload::GlobalSection(own) => {
                for global in own {
                    for operator in global.map_err(unreadable)?.init_expr.get_operators_reader() {
                        if matches!(operator.map_err(unreadable)?,
                            Operator::GlobalGet { global_index } if global_index < globals)
                        {
                            return Err(REFUSED);
                        }
                    }
                }
            },
            _ => {},
        }
    }
    Ok(())
}

/// Where the type check sees each instruction of a function body or constant
/// expression begin.
///
/// The interpreter decodes instructions with its own parser. It compares every
/// start with this one, because the check says nothing about a program that is
/// cut into instructions in another way.
pub struct InstructionStarts<'a>(OperatorsReader<'a>);

impl<'a> InstructionStarts<'a> {
    /// `code` begins at its first instruction, after the locals.
    #[must_use]
    pub fn new(code: &'a [u8]) -> Self {
        Self(OperatorsReader::new(BinaryReader::new_features(
            code, 0, FEATURES,
        )))
    }

    /// The offset of the next instruction, or `None` after the last one.
    ///
    /// # Errors
    ///
    /// The bytes there are no instruction.
    pub fn next_start(&mut self) -> Result<Option<usize>> {
        if self.0.eof() {
            return Ok(None);
        }
        let (_, start) = self
            .0
            .read_with_offset()
            .map_err(|_| Error::parse_error("Not a WebAssembly instruction"))?;
        usize::try_from(start)
            .map(Some)
            .map_err(|_| Error::parse_error("Instruction offset out of range"))
    }
}
