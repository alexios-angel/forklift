//! The `scf` dialect: loops and conditions whose bodies are regions.
//!
//! What a declaration can't hold follows `mlir/lib/Dialect/SCF/IR/SCF.cpp` of LLVM 23.1.4.

mod checks;
mod flow;
#[rustfmt::skip]
mod ops;
mod patterns;
mod syntax;

use std::sync::Arc;

use forklift_ir::dialect::Dialect;

pub use flow::trip_count;
pub use ops::*;
pub use syntax::SWITCH_CASES;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = ops::declarations();
    flow::add(&mut dialect);
    dialect.directives.push(SWITCH_CASES);
    dialect.add_syntax(&syntax::OWN);
    dialect.add_checks(&checks::BEFORE_REGIONS, &checks::AFTER_REGIONS);
    dialect.op_mut("if").fold = Some(Arc::new(patterns::swap_if_inverted));
    patterns::add(&mut dialect);
    dialect
}
