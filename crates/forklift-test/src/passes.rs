//! The passes of MLIR's own tests. They run one part of the code, or show what it finds out.
//!
//! They follow `mlir/test/lib` of LLVM 23.1.4.

mod functions;
mod ir;
mod show;
mod symbols;

use forklift_ir::body::OpRef;
use forklift_passes::pass::Pass;

/// All of them.
#[must_use]
pub fn passes() -> Vec<Pass> {
    [ir::passes(), show::passes(), functions::passes(), symbols::passes()].concat()
}

/// Looks at all that is inside an operation, and at last at the operation itself.
fn walk<'a>(op: OpRef<'a>, look: &mut dyn FnMut(OpRef<'a>)) {
    op.directly_inside().for_each(|inner| walk(inner, look));
    look(op);
}
