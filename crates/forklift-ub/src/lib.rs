//! The `ub` dialect: poison, and places that can't be reached.

#[rustfmt::skip]
mod ops;

use forklift_ir::dialect::Dialect;

pub use ops::*;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    ops::declarations()
}
