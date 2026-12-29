//! How operations of the `test` dialect get simpler.

use std::sync::Arc;

use forklift_arith::ConstantOp;
use forklift_func::CallOp;
use forklift_ir::body::{OpId, OpState};
use forklift_ir::data::{Attr, Type};
use forklift_ir::dialect::Dialect;
use forklift_ir::location::Loc;
use forklift_ir::rewrite::{Folded, Folding, Outcome, Pattern, Rewriter};

/// Adds the folds and patterns.
pub fn add(dialect: &mut Dialect) {
    type OwnFold = fn(&mut Folding<'_>) -> Option<Outcome>;
    let folds: [(&str, OwnFold); 9] = [
        ("constant", |this| this.this().attr(this.cx, "value").map(Into::into)),
        ("op_with_region_fold", |this| Some(this.operand(0).into())),
        ("op_with_variadic_results_and_folder", |this| {
            let all = this.this().operands();
            Some(Outcome::Known(all.map(Folded::Value).collect()))
        }),
        ("op_in_place_fold", keep_constant),
        ("op_in_place_self_fold", |this| set_once(this, "folded", Attr::UNIT)),
        // It fails, so that what its trait says is done instead.
        ("op_involution_trait_failing_operation_fold", |_| None),
        ("op_involution_trait_succesful_operation_fold", |this| {
            let operand = this.operand(0);
            this.body.maker(operand).map(|_| operand.into())
        }),
        ("fold_with_fold_adaptor", add_up),
        ("manual_cpp_op_with_fold", |this| this.constant(0).map(Into::into)),
    ];
    for (name, fold) in folds {
        dialect.op_mut(name).fold = Some(Arc::new(fold));
    }
    let to_call = Pattern::new("FoldToCallOpPattern", "test.fold_to_call_op", |rewriter, op| {
        let callee = rewriter.op(op).attr(rewriter.cx, "callee")?;
        let loc = rewriter.body.loc(op);
        rewriter.replace_with(op, CallOp::make(rewriter.cx, loc, &[], &[], callee));
        Some(())
    });
    dialect.op_mut("fold_to_call_op").canonicalize.push(to_call);
    let name = "test.op_with_region_pattern";
    let remove = Pattern::new("TestRemoveOpWithInnerOps", name, |rewriter, op| {
        rewriter.erase(op);
        Some(())
    });
    dialect.op_mut("op_with_region_pattern").canonicalize.push(remove);
    let name = "test.dialect_canonicalizable";
    dialect.canonicalize.push(Pattern::new("dialectCanonicalizationPattern", name, to_42));
    dialect.materialize = Some(Arc::new(constant));
    dialect.keeps_constants = Some(|cx, op| cx.op_name(op.name()) == "test.one_region_op");
}

fn constant(rewriter: &mut Rewriter<'_>, value: Attr, ty: Type, loc: Loc) -> Option<OpId> {
    let cx = rewriter.cx;
    let state = OpState::new(cx.name("test.constant"), loc).results(&[ty]).set(cx, "value", value);
    Some(rewriter.insert(state))
}

fn to_42(rewriter: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let ty = rewriter.op(op).result_types().next()?;
    let state = ConstantOp::make(rewriter.cx, rewriter.body.loc(op), ty, rewriter.cx.int(ty, 42));
    rewriter.replace_with(op, state);
    Some(())
}

/// Writes what the operand always is into the attribute `attr`.
fn keep_constant(this: &mut Folding<'_>) -> Option<Outcome> {
    let known = this.constant(0).filter(|&known| this.cx.as_int(known).is_some())?;
    set_once(this, "attr", known)
}

fn set_once(this: &mut Folding<'_>, name: &str, value: Attr) -> Option<Outcome> {
    if this.this().attr(this.cx, name).is_some() {
        return None;
    }
    this.body.set_attr(this.cx, this.op, name, value);
    Some(Outcome::Changed)
}

/// The sum of the known operands, each times the number of its kind, and of the blocks times 4.
fn add_up(this: &mut Folding<'_>) -> Option<Outcome> {
    let op = this.this();
    let known = |at: usize| this.constant(at).and_then(|value| this.cx.as_i64(value)).unwrap_or(0);
    let times = |factor: i64, name: &str| {
        op.operand_range(this.cx, name).map(|at| factor.wrapping_mul(known(at))).sum::<i64>()
    };
    let blocks = op.body.region_blocks(*op.regions().first()?).count() as i64;
    let sum = times(1, "op") + times(2, "variadic") + times(3, "var_of_var") + 4 * blocks;
    Some(this.cx.int(this.result_type(), sum).into())
}
