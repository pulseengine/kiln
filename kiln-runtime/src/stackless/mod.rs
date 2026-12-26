//! Stackless WebAssembly execution engine
//!
//! This module implements a stackless version of the WebAssembly execution
//! engine that doesn't rely on the host language's call stack, making it
//! suitable for environments with limited stack space and for no_std contexts.
//!
//! The stackless engine uses a state machine approach to track execution state
//! and allows for pausing and resuming execution at any point.

use alloc::string::String;

mod coop_threads;
pub mod engine;
pub mod extensions;
pub mod frame;
pub mod simd_ops;
#[cfg(all(test, feature = "std"))]
mod stack_height_tests;

pub mod tail_call;

pub use engine::{StacklessCallbackRegistry, StacklessEngine, StacklessStack};

/// Result of stackless execution containing completion status and return values.
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionResult {
    /// Execution completed successfully with return values.
    Completed(
        kiln_foundation::bounded::BoundedVec<
            kiln_foundation::Value,
            16,
            kiln_foundation::safe_memory::NoStdProvider<1024>,
        >,
    ),
    /// Execution yielded and can be resumed.
    Yielded(YieldInfo),
    /// Execution is waiting for an external resource.
    Waiting(u32),
    /// Fuel was exhausted.
    FuelExhausted,
}

/// Information about a yielded execution that can be resumed later.
#[derive(Debug, Clone, PartialEq)]
pub struct YieldInfo {
    /// Current instruction pointer position.
    pub instruction_pointer: u32,
    /// Current operand stack state.
    pub operand_stack: kiln_foundation::bounded::BoundedVec<
        kiln_foundation::Value,
        256,
        kiln_foundation::safe_memory::NoStdProvider<4096>,
    >,
    /// Current local variables.
    pub locals: kiln_foundation::bounded::BoundedVec<
        kiln_foundation::Value,
        128,
        kiln_foundation::safe_memory::NoStdProvider<2048>,
    >,
    /// Current call stack.
    pub call_stack: kiln_foundation::bounded::BoundedVec<
        u32,
        64,
        kiln_foundation::safe_memory::NoStdProvider<512>,
    >,
}

/// Internal state of the stackless execution engine.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineState {
    /// Current instruction pointer position.
    pub instruction_pointer: u32,
    /// Current operand stack state.
    pub operand_stack: kiln_foundation::bounded::BoundedVec<
        kiln_foundation::Value,
        256,
        kiln_foundation::safe_memory::NoStdProvider<4096>,
    >,
    /// Current local variables.
    pub locals: kiln_foundation::bounded::BoundedVec<
        kiln_foundation::Value,
        128,
        kiln_foundation::safe_memory::NoStdProvider<2048>,
    >,
    /// Current call stack.
    pub call_stack: kiln_foundation::bounded::BoundedVec<
        u32,
        64,
        kiln_foundation::safe_memory::NoStdProvider<512>,
    >,
}

/// Type alias for stackless execution state.
pub type StacklessExecutionState = EngineState;
pub use frame::StacklessFrame;
