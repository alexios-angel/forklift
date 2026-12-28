//! The `builtin` dialect: the module, and casts that wait for a conversion to end.

use std::sync::Arc;

use crate::body::OpRef;
use crate::context::Context;
use crate::declare::load;
use crate::dialect::{Dialect, Trait};
use crate::location::Checked;
use crate::rewrite::{Folded, Folding, Outcome};

/// The dialect, which every context has.
///
/// # Panics
/// Never: the declarations are part of the program, and a test reads them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("builtin.toml")).expect("right declarations");
    let module = dialect.op_mut("module");
    module.traits.push(Trait::DefaultDialect);
    module.verify = Some(Arc::new(verify_module));
    let cast = dialect.op_mut("unrealized_conversion_cast");
    cast.verify = Some(Arc::new(verify_cast));
    cast.fold = Some(Arc::new(fold_cast));
    dialect
}

/// A cast to the same types gives its operands, and one back gives those of the first cast. This
/// follows `mlir/lib/IR/BuiltinDialect.cpp` of LLVM 23.1.4.
fn fold_cast(this: &mut Folding<'_>) -> Option<Outcome> {
    let op = this.this();
    let known = |op: OpRef<'_>| Some(Outcome::Known(op.operands().map(Folded::Value).collect()));
    if op.operand_types().eq(op.result_types()) {
        return known(op);
    }
    let first = op.body.op(op.body.maker(op.operands().next()?)?);
    let is_way_back = first.name() == op.name()
        && first.results().eq(op.operands())
        && first.operand_types().eq(op.result_types());
    is_way_back.then(|| known(first))?
}

fn verify_module(cx: &Context, op: OpRef<'_>) -> Checked {
    let entries = cx.entries(op.body.attrs(op.id)).iter();
    match entries.map(|entry| cx.text(entry.0)).find(|name| !name.contains('.')) {
        None => Ok(()),
        Some(name) => {
            let message = "can only contain attributes with dialect-prefixed names, found: ";
            Err(op.op_error(cx, &format!("{message}'{name}'")))
        }
    }
}

fn verify_cast(cx: &Context, op: OpRef<'_>) -> Checked {
    if op.results().len() == 0 {
        return Err(op.op_error(cx, "expected at least one result for cast operation"));
    }
    Ok(())
}
