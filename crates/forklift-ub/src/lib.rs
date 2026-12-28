//! The `ub` dialect: poison, and places that can't be reached.

#[rustfmt::skip]
mod ops;

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpId;
use forklift_ir::data::{Attr, AttrData, Type};
use forklift_ir::dialect::Dialect;
use forklift_ir::location::Loc;
use forklift_ir::rewrite::Rewriter;

pub use ops::*;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = ops::declarations();
    let poison = dialect.op_mut("poison");
    poison.fold = Some(Arc::new(|this| this.this().attr(this.cx, "value").map(Into::into)));
    dialect.materialize = Some(Arc::new(constant));
    dialect
}

/// `#ub.poison`, which stands for a value that nothing may depend on.
///
/// # Panics
/// If the dialect isn't in the context.
#[must_use]
pub fn poison(cx: &Context) -> Attr {
    let definition = cx.attr_number("ub", "poison").expect("the ub dialect");
    cx.attr(AttrData::Dialect { definition, params: [].into() })
}

/// Whether an attribute is `#ub.poison`.
#[must_use]
pub fn is_poison(cx: &Context, attr: Attr) -> bool {
    let AttrData::Dialect { definition, .. } = cx.attr_data(attr) else { return false };
    cx.attr_number("ub", "poison") == Some(*definition)
}

/// Makes a `ub.poison` for `#ub.poison`.
pub fn constant(rewriter: &mut Rewriter<'_>, value: Attr, ty: Type, loc: Loc) -> Option<OpId> {
    if !is_poison(rewriter.cx, value) {
        return None;
    }
    let state = PoisonOp::make(rewriter.cx, loc, ty).set(rewriter.cx, "value", value);
    Some(rewriter.insert(state))
}
