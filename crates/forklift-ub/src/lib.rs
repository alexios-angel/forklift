//! The `ub` dialect: poison, and places that can't be reached.

use forklift_ir::declare::load;
use forklift_ir::dialect::Dialect;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    load(include_str!("ub.toml")).expect("right declarations")
}
