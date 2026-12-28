//! Short ways to make what the patterns of other dialects need.

use forklift_ir::body::{Body, OpId, ValueId};
use forklift_ir::context::Context;
use forklift_ir::data::Type;
use forklift_ir::rewrite::Rewriter;

use crate::{ConstantOp, SelectOp, XOrIOp};

/// Makes a constant whole number for an operation, where new operations go.
pub fn number(rw: &mut Rewriter<'_>, like: OpId, ty: Type, number: i64) -> ValueId {
    let value = rw.cx.int(ty, number);
    let constant = rw.insert(ConstantOp::make(rw.cx, rw.body.loc(like), ty, value));
    rw.body.result(constant, 0)
}

/// Makes a choice between two values for an operation. Two that are the same need none.
pub fn choose(
    rw: &mut Rewriter<'_>,
    like: OpId,
    condition: ValueId,
    yes: ValueId,
    no: ValueId,
) -> ValueId {
    if yes == no {
        return yes;
    }
    let ty = rw.body.type_of(yes);
    let select = rw.insert(SelectOp::make(rw.cx, rw.body.loc(like), condition, yes, no, ty));
    rw.body.result(select, 0)
}

/// The value that this one is the inverse of, if it is made as `x ^ 1`.
#[must_use]
pub fn inverse_of(cx: &Context, body: &Body, value: ValueId) -> Option<ValueId> {
    let xor = XOrIOp::view(cx, body.op(body.maker(value)?))?;
    let one = cx.as_int(body.constant(cx, xor.rhs())?)?;
    one.is_one().then(|| xor.lhs())
}
