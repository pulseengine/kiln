//! Capability-based WebAssembly execution engine
//!
//! This module provides a unified engine abstraction that uses capabilities
//! to enforce different safety levels (QM, ASIL-A, ASIL-B).

pub mod builder;
pub mod capability_engine;
pub mod presets;

pub use builder::EngineBuilder;
pub use capability_engine::{
    CapabilityAwareEngine, CapabilityEngine, EnginePreset, EngineResourceLimits, InstanceHandle,
    ModuleHandle,
};
pub use presets::{asil_a, asil_b, asil_c, asil_d, qm};

use kiln_error::{Error, Result};
use kiln_foundation::Value;

/// Map the core results of `wasi:cli/run.run` to the guest's outcome.
///
/// `run` returns `result<_, _>`, which the Canonical ABI lowers to a single
/// i32 discriminant. `0` (ok) is success; `1` (err) ends the guest with exit
/// status 1, as wasmtime does. Anything else is not a valid `result<_, _>` and
/// is refused rather than read as success.
pub fn run_result_status(results: &[Value]) -> Result<()> {
    match results {
        [Value::I32(0)] => Ok(()),
        [Value::I32(1)] => Err(Error::guest_exit(1)),
        _ => Err(Error::runtime_error(
            "wasi:cli/run returned a value that is not a result<_, _> discriminant (0 or 1)",
        )),
    }
}
