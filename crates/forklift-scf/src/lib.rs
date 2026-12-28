//! The `scf` dialect: loops and conditions whose bodies are regions.
//!
//! What a declaration can't hold follows `mlir/lib/Dialect/SCF/IR/SCF.cpp` of LLVM 23.1.4.

mod checks;
mod flow;
#[rustfmt::skip]
mod ops;
mod syntax;

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::dialect::{Dialect, Parse, Print, Verify};
use forklift_ir::location::Checked;
use forklift_ir::text::{OpReader, ParsedOp, Printer};

pub use flow::trip_count;
pub use ops::*;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = ops::declarations();
    flow::add(&mut dialect);
    dialect.directives.push(syntax::SWITCH_CASES);
    for (name, parse, print) in syntax::OWN {
        let op = dialect.op_mut(name);
        (op.parse, op.print) = (Some(Arc::new(parse) as Parse), Some(Arc::new(print) as Print));
    }
    for (name, check) in checks::BEFORE_REGIONS {
        dialect.op_mut(name).verify = Some(Arc::new(check) as Verify);
    }
    for (name, check) in checks::AFTER_REGIONS {
        dialect.op_mut(name).verify_regions = Some(Arc::new(check) as Verify);
    }
    dialect
}

/// Reads an operation's own syntax.
type Read = for<'a> fn(&mut OpReader<'a>, &mut ParsedOp) -> Checked;
/// Writes it.
type Write = for<'a> fn(&mut Printer<'a>, OpRef<'a>);
/// Checks an operation.
type Check = fn(&Context, OpRef<'_>) -> Checked;
