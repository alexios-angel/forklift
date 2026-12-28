//! The `arith` dialect: arithmetic on integers and floating-point numbers.
//!
//! What a declaration can't hold follows `mlir/lib/Dialect/Arith/IR/ArithOps.cpp` of LLVM 23.1.4.

mod compare;
mod folds;
pub mod make;
mod numbers;
#[rustfmt::skip]
mod ops;
mod patterns;

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{AttrData, Sign, Type, TypeData};
use forklift_ir::declare::shape_fits;
use forklift_ir::dialect::Dialect;
use forklift_ir::effects::Early;
use forklift_ir::int::Int;
use forklift_ir::interfaces::{FitsCast, SetName};
use forklift_ir::location::Checked;
use forklift_ir::text::{OpReader, ParsedOp, Printer};

use folds::FOLDS;
use numbers::one;
pub use ops::*;
use patterns::{materialize, patterns};

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = ops::declarations();
    let constant = dialect.op_mut("constant");
    constant.verify = Some(Arc::new(verify_constant));
    constant.interfaces.result_names = Some(name_constant);
    let select = dialect.op_mut("select");
    select.verify = Some(Arc::new(verify_select));
    select.parse = Some(Arc::new(parse_select));
    select.print = Some(Arc::new(print_select));
    for (names, fits) in CASTS {
        for name in names {
            dialect.op_mut(name).interfaces.cast = Some(fits);
        }
    }
    for (name, fold) in FOLDS {
        dialect.op_mut(name).fold = Some(Arc::new(fold));
    }
    for (name, patterns) in patterns() {
        dialect.op_mut(name).canonicalize = patterns;
    }
    dialect.materialize = Some(Arc::new(materialize));
    for (name, early) in EARLY {
        dialect.op_mut(name).interfaces.early = Some(early);
    }
    dialect
}

type CanBeEarly = fn(&Context, OpRef<'_>) -> Early;

/// When divisions can be done although it isn't sure that they would have been: when they always
/// have a result.
const EARLY: [(&str, CanBeEarly); 6] = [
    ("divui", |cx, op| divides(cx, op, Int::is_zero)),
    ("ceildivui", |cx, op| divides(cx, op, Int::is_zero)),
    ("remui", |cx, op| divides(cx, op, Int::is_zero)),
    ("remsi", |cx, op| divides(cx, op, Int::is_zero)),
    ("divsi", |cx, op| divides(cx, op, |by| by.is_zero() || by.is_all_ones())),
    ("ceildivsi", |cx, op| divides(cx, op, |by| by.is_zero() || by.is_all_ones())),
];

fn divides(cx: &Context, op: OpRef<'_>, is_bad: impl Fn(&Int) -> bool) -> Early {
    let divisor: Option<Int> = one(cx, op.body.constant(cx, op.operand(1)));
    if divisor.is_some_and(|by| !is_bad(&by)) { Early::Yes } else { Early::No }
}

/// Which casts are possible. The C++ has checks of the widths besides these, with messages of their
/// own that are never seen: a cast that fails one of them isn't possible either.
const CASTS: [(&[&str], FitsCast); 6] = [
    (&["extf", "extsi", "extui", "scaling_extf"], |cx, from, to| {
        same_form(cx, from, to) && width(cx, from) < width(cx, to)
    }),
    (&["truncf", "trunci", "scaling_truncf"], |cx, from, to| {
        same_form(cx, from, to) && width(cx, from) > width(cx, to)
    }),
    (&["convertf"], |cx, from, to| {
        let differ = cx.scalar_type(from[0]) != cx.scalar_type(to[0]);
        same_form(cx, from, to) && differ && width(cx, from) == width(cx, to)
    }),
    (&["bitcast"], |cx, from, to| same_form(cx, from, to) && width(cx, from) == width(cx, to)),
    (&["index_cast", "index_castui"], |cx, from, to| {
        let is_index = |types: &[Type]| cx.scalar_type(types[0]) == Type::INDEX;
        same_form(cx, from, to) && is_index(from) != is_index(to)
    }),
    (&["fptosi", "fptoui", "sitofp", "uitofp"], same_form),
];

/// Whether what goes in and what comes out have the same shape, if both are tensors also with the
/// same encoding. There is one of each; only the scaling casts have a second operand.
fn same_form(cx: &Context, from: &[Type], to: &[Type]) -> bool {
    let encoding = |ty| match cx.type_data(ty) {
        TypeData::Tensor { encoding, .. } => Some(*encoding),
        _ => None,
    };
    let encodings = encoding(from[0]).zip(encoding(to[0]));
    encodings.is_none_or(|(from, to)| from == to) && shape_fits(cx, from[0], to[0])
}

fn width(cx: &Context, types: &[Type]) -> Option<u32> {
    cx.width(cx.scalar_type(types[0]))
}

fn verify_constant(cx: &Context, op: OpRef<'_>) -> Checked {
    let (Some(value), Some(ty)) = (op.attr(cx, "value"), op.result_types().next()) else {
        return Ok(());
    };
    let sign = match cx.type_data(cx.scalar_type(ty)) {
        TypeData::Integer { sign, .. } => *sign,
        _ => Sign::None,
    };
    let (is_right, is_splat) = match cx.attr_data(value) {
        AttrData::Dense { .. } => (true, cx.elements(value).is_some_and(|all| all.len() == 1)),
        AttrData::Integer { .. }
        | AttrData::Float { .. }
        | AttrData::DenseStrings { .. }
        | AttrData::Sparse { .. }
        | AttrData::Resource { .. } => (true, false),
        _ => (false, false),
    };
    let is_scalable =
        matches!(cx.type_data(ty), TypeData::Vector { scalable, .. } if scalable.contains(&true));
    let problem = if sign != Sign::None {
        "integer return type must be signless"
    } else if !is_right {
        "value must be an integer, float, or elements attribute"
    } else if is_scalable && !is_splat {
        "initializing scalable vectors with elements attribute is not supported unless it's a \
         vector splat"
    } else {
        return Ok(());
    };
    Err(op.op_error(cx, problem))
}

/// Names a constant after its value: `%c4_i32`, `%true` or `%cst`.
fn name_constant(cx: &Context, op: OpRef<'_>, set: SetName<'_>) {
    let value = op.attr(cx, "value");
    let ty = op.result_types().next();
    let name = match value.and_then(|value| cx.as_int(value)).zip(ty) {
        Some((value, Type::I1)) => if value.is_zero() { "false" } else { "true" }.to_owned(),
        Some((value, Type::INDEX)) => format!("c{}", value.signed()),
        Some((value, ty)) => format!("c{}_{}", value.signed(), cx.show_type(ty)),
        None => "cst".to_owned(),
    };
    op.results().for_each(|result| set(result, &name));
}

/// Checks what the declaration can't: it compares only the sizes.
fn verify_select(cx: &Context, op: OpRef<'_>) -> Checked {
    let (Some(condition), Some(result)) = (op.operand_types().next(), op.result_types().next())
    else {
        return Ok(());
    };
    let wanted = cx.with_element(result, Type::I1);
    if condition == Type::I1 || condition == wanted {
        return Ok(());
    }
    let got = cx.quoted(condition);
    let has_mask = !matches!(cx.type_data(result), TypeData::MemRef { .. });
    let message = if has_mask {
        let wanted = cx.quoted(wanted);
        format!(
            "expected condition type to have the same shape as the result type, expected {wanted}, \
             but got {got}"
        )
    } else {
        format!("expected condition to be a signless i1, but got {got}")
    };
    Err(op.op_error(cx, &message))
}

/// Reads `%condition, %a, %b : i32`. A condition that isn't one `i1` has its type first.
fn parse_select(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let at = r.text.loc_at(r.text.place());
    let operands = r.operands_exactly(3)?;
    r.optional_dict(false, op)?;
    r.text.literal(":")?;
    let mut ty = r.text.ty()?;
    let mut condition = Type::I1;
    if r.text.accept(",") {
        condition = ty;
        ty = r.text.ty()?;
    }
    op.results.push(ty);
    r.resolve_all(&operands, &[condition, ty, ty], at, op)
}

fn print_select<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let cx = p.context();
    p.text(" ");
    p.values(op.operands());
    p.optional_dict(&op.all_attrs(cx), false, &[]);
    p.text(" : ");
    let condition = op.operand_types().next();
    if let Some(condition) = condition.filter(|&ty| cx.element_type(ty).is_some()) {
        p.ty(condition);
        p.text(", ");
    }
    p.types(op.result_types());
}
