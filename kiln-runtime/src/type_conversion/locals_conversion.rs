//! Type conversion utilities for local variables
//!
//! This module provides conversion between different representations of local
//! variables used in the Kiln execution pipeline.

use alloc::vec::Vec;

use kiln_error::{Error, Result};
use kiln_foundation::{
    MemoryProvider,
    bounded::BoundedVec,
    budget_aware_provider::CrateId,
    safe_managed_alloc,
    types::{LocalEntry, ValueType},
};

use crate::bounded_runtime_infra::{RuntimeProvider, create_runtime_provider};

/// Convert a flat `Vec<ValueType>` to a `BoundedVec<LocalEntry>` by grouping
/// consecutive types of the same kind into LocalEntry structs with count and
/// type.
pub fn convert_locals_to_bounded_with_provider(
    locals: &[ValueType],
    provider: RuntimeProvider,
) -> Result<BoundedVec<LocalEntry, 256, RuntimeProvider>> {
    let mut bounded_locals = BoundedVec::new(provider)?;

    if locals.is_empty() {
        return Ok(bounded_locals);
    }

    // The entries are stored as bytes; a type that cannot be read back would
    // leave its variable, and so the last one of the function, without a place.
    if locals.iter().any(|ty| ValueType::from_binary(ty.to_binary()).is_err()) {
        return Err(Error::validation_error(
            "local variable has a type kiln does not support yet (nullref, nullexternref or nullexnref)",
        ));
    }

    // Group consecutive locals of the same type
    let mut current_type = locals[0];
    let mut current_count = 1u32;

    for &local_type in &locals[1..] {
        if local_type == current_type {
            current_count += 1;
        } else {
            // Add the accumulated group
            bounded_locals.push(LocalEntry {
                count: current_count,
                value_type: current_type,
            })?;

            // Start new group
            current_type = local_type;
            current_count = 1;
        }
    }

    // Add the final group
    bounded_locals.push(LocalEntry {
        count: current_count,
        value_type: current_type,
    })?;

    Ok(bounded_locals)
}

/// Convert a flat `Vec<ValueType>` to a `BoundedVec<LocalEntry>` by grouping
/// consecutive types of the same kind into LocalEntry structs with count and
/// type.
///
/// This is a backward-compatible wrapper that creates its own provider.
pub fn convert_locals_to_bounded(
    locals: &[ValueType],
) -> Result<BoundedVec<LocalEntry, 256, RuntimeProvider>> {
    let provider = create_runtime_provider()?;
    convert_locals_to_bounded_with_provider(locals, provider)
}

/// Convert a `BoundedVec<LocalEntry>` back to a flat `Vec<ValueType>`
/// This is useful for compatibility with APIs that expect the flat
/// representation
pub fn expand_locals_to_flat(
    bounded_locals: &BoundedVec<LocalEntry, 256, RuntimeProvider>,
) -> Result<Vec<ValueType>> {
    let mut flat_locals = Vec::new();

    for local_entry in bounded_locals.iter() {
        for _ in 0..local_entry.count {
            flat_locals.push(local_entry.value_type);
        }
    }

    Ok(flat_locals)
}
