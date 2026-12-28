//! What each operation gives when enough is known about its operands.
//!
//! This follows the folders in `mlir/lib/Dialect/Arith/IR/ArithOps.cpp` of LLVM 23.1.4, in their
//! order. Where one of them changes what a program means, a comment here says so.

use std::cmp::Ordering;

use forklift_ir::Context;
use forklift_ir::body::{OpRef, ValueId};
use forklift_ir::data::{Attr, AttrData, Type};
use forklift_ir::float::{Float, FloatKind, FloatOp, Round};
use forklift_ir::int::Int;
use forklift_ir::rewrite::{Folded, Folding, Outcome};
use forklift_ub::is_poison;
use smallvec::smallvec;

use crate::numbers::{binary, fill, one, unary, whole, zero};
use crate::ops::*;

type This<'a, 'b> = &'a mut Folding<'b>;
type Folder = fn(This<'_, '_>) -> Option<Outcome>;

/// The fold of each operation that has one.
pub const FOLDS: [(&str, Folder); 52] = [
    ("addf", addf),
    ("addi", addi),
    ("addui_extended", addui_extended),
    ("andi", andi),
    ("bitcast", bitcast),
    ("ceildivsi", ceildivsi),
    ("ceildivui", ceildivui),
    ("cmpf", cmpf),
    ("cmpi", cmpi),
    ("constant", |this| this.this().attr(this.cx, "value").map(Into::into)),
    ("convertf", convertf),
    ("divf", divf),
    ("divsi", divsi),
    ("divui", divui),
    ("extf", extf),
    ("extsi", extsi),
    ("extui", extui),
    ("floordivsi", floordivsi),
    ("flush_denormals", flush_denormals),
    ("fptosi", |this| float_to_int(this, true)),
    ("fptoui", |this| float_to_int(this, false)),
    ("index_cast", index_cast),
    ("index_castui", index_castui),
    ("maximumf", maximumf),
    ("maxnumf", maxnumf),
    ("maxsi", maxsi),
    ("maxui", maxui),
    ("minimumf", minimumf),
    ("minnumf", minnumf),
    ("minsi", minsi),
    ("minui", minui),
    ("mulf", mulf),
    ("muli", muli),
    ("mulsi_extended", mulsi_extended),
    ("mului_extended", mului_extended),
    ("negf", negf),
    ("ori", ori),
    ("remf", remf),
    ("remsi", remsi),
    ("remui", remui),
    ("select", select),
    ("shli", shli),
    ("shrsi", shrsi),
    ("shrui", shrui),
    ("sitofp", |this| int_to_float(this, true)),
    ("subf", subf),
    ("subi", subi),
    ("subui_extended", subui_extended),
    ("truncf", truncf),
    ("trunci", trunci),
    ("uitofp", |this| int_to_float(this, false)),
    ("xori", xori),
];

// ---- Looking at operands ------------------------------------------------------------------------

/// The operation that makes a value.
fn maker<'a>(this: &'a Folding<'_>, value: ValueId) -> Option<OpRef<'a>> {
    this.body.maker(value).map(|op| this.body.op(op))
}

/// The whole number that an operand always is.
fn int(this: &Folding<'_>, at: usize) -> Option<Int> {
    one(this.cx, this.constant(at))
}

/// The floating-point number that an operand always is.
fn float(this: &Folding<'_>, at: usize) -> Option<Float> {
    one(this.cx, this.constant(at))
}

fn is_zero(this: &Folding<'_>, at: usize) -> bool {
    int(this, at).is_some_and(|value| value.is_zero())
}

fn is_one(this: &Folding<'_>, at: usize) -> bool {
    int(this, at).is_some_and(|value| value.is_one())
}

fn is_float(this: &Folding<'_>, at: usize, wanted: f64) -> bool {
    float(this, at).is_some_and(|value| value == Float::from_f64(value.kind(), wanted))
}

/// Computes with two constants of the type of the first result.
fn ints(this: &Folding<'_>, compute: impl FnMut(&Int, &Int) -> Option<Int>) -> Option<Attr> {
    binary(this.cx, [this.constant(0), this.constant(1)], this.result_type(), compute)
}

fn floats(this: &Folding<'_>, compute: impl Fn(Float, Float) -> Option<Float>) -> Option<Attr> {
    let operands = [this.constant(0), this.constant(1)];
    binary(this.cx, operands, this.result_type(), |a, b| compute(*a, *b))
}

/// The type of the numbers that the first result is made of.
fn result_element(this: &Folding<'_>) -> Type {
    this.cx.scalar_type(this.result_type())
}

fn result_width(this: &Folding<'_>) -> Option<u32> {
    this.cx.width(result_element(this))
}

fn result_kind(this: &Folding<'_>) -> Option<FloatKind> {
    float_kind(this.cx, this.result_type())
}

/// The format of the numbers that a type is made of.
pub fn float_kind(cx: &Context, ty: Type) -> Option<FloatKind> {
    use forklift_ir::data::TypeData::Float;
    if let Float(kind) = cx.type_data(cx.scalar_type(ty)) { Some(*kind) } else { None }
}

fn known(result: Option<Attr>) -> Option<Outcome> {
    result.map(Into::into)
}

fn known_zero(this: &Folding<'_>) -> Option<Outcome> {
    known(zero(this.cx, this.result_type()))
}

fn two(first: Folded, second: Attr) -> Option<Outcome> {
    Some(Outcome::Known(smallvec![first, Folded::Attr(second)]))
}

// ---- Sums and products --------------------------------------------------------------------------

fn addi(this: This<'_, '_>) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    if is_zero(this, 1) {
        return Some(a.into());
    }
    // (x - b) + b, and a + (x - a)
    for (sum, other) in [(a, b), (b, a)] {
        let sub = maker(this, sum).and_then(|op| SubIOp::view(this.cx, op));
        if let Some(sub) = sub.filter(|sub| sub.rhs() == other) {
            return Some(sub.lhs().into());
        }
    }
    known(ints(this, |a, b| Some(a.add(b))))
}

fn subi(this: This<'_, '_>) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    // There is no constant for a tensor whose size isn't known.
    if let Some(zero) = zero(this.cx, this.result_type()).filter(|_| a == b) {
        return Some(zero.into());
    }
    if is_zero(this, 1) {
        return Some(a.into());
    }
    if let Some(add) = maker(this, a).and_then(|op| AddIOp::view(this.cx, op)) {
        if b == add.rhs() {
            return Some(add.lhs().into());
        }
        if b == add.lhs() {
            return Some(add.rhs().into());
        }
    }
    let sub = maker(this, b).and_then(|op| SubIOp::view(this.cx, op));
    if let Some(sub) = sub.filter(|sub| sub.lhs() == a) {
        return Some(sub.rhs().into());
    }
    known(ints(this, |a, b| Some(a.sub(b))))
}

fn muli(this: This<'_, '_>) -> Option<Outcome> {
    if is_zero(this, 1) {
        return Some(this.operand(1).into());
    }
    if is_one(this, 1) {
        return Some(this.operand(0).into());
    }
    known(ints(this, |a, b| Some(a.mul(b))))
}

/// The second result of an operation with a flag or a carry, computed from two constants.
fn second(
    this: &Folding<'_>,
    operands: [Option<Attr>; 2],
    compute: impl Fn(&Int, &Int) -> Int,
) -> Option<Attr> {
    let ty = this.body.type_of(this.body.result(this.op, 1));
    binary(this.cx, operands, ty, |a, b| Some(compute(a, b)))
}

fn flag(is_set: bool) -> Int {
    Int::from_u64(1, is_set.into())
}

fn addui_extended(this: This<'_, '_>) -> Option<Outcome> {
    if is_zero(this, 1) {
        return two(Folded::Value(this.operand(0)), no_flag(this)?);
    }
    let sum = ints(this, |a, b| Some(a.add(b)))?;
    // The sum of two numbers is less than one of them if it didn't fit.
    let carry = |sum: &Int, a: &Int| flag(sum.cmp_unsigned(a) == Ordering::Less);
    two(Folded::Attr(sum), second(this, [Some(sum), this.constant(0)], carry)?)
}

fn subui_extended(this: This<'_, '_>) -> Option<Outcome> {
    if is_zero(this, 1) {
        return two(Folded::Value(this.operand(0)), no_flag(this)?);
    }
    if this.operand(0) == this.operand(1) {
        return two(Folded::Attr(zero(this.cx, this.result_type())?), no_flag(this)?);
    }
    let difference = ints(this, |a, b| Some(a.sub(b)))?;
    let borrow = |a: &Int, b: &Int| flag(a.cmp_unsigned(b) == Ordering::Less);
    let operands = [this.constant(0), this.constant(1)];
    two(Folded::Attr(difference), second(this, operands, borrow)?)
}

fn no_flag(this: &Folding<'_>) -> Option<Attr> {
    zero(this.cx, this.body.type_of(this.body.result(this.op, 1)))
}

fn mulsi_extended(this: This<'_, '_>) -> Option<Outcome> {
    extended(this, Int::mul_high_signed)
}

fn mului_extended(this: This<'_, '_>) -> Option<Outcome> {
    if is_one(this, 1) {
        return two(Folded::Value(this.operand(0)), zero(this.cx, this.result_type())?);
    }
    extended(this, Int::mul_high_unsigned)
}

fn extended(this: &Folding<'_>, high: impl Fn(&Int, &Int) -> Int) -> Option<Outcome> {
    if let Some(zero) = this.constant(1).filter(|_| is_zero(this, 1)) {
        return two(Folded::Attr(zero), zero);
    }
    let low = ints(this, |a, b| Some(a.mul(b)))?;
    two(Folded::Attr(low), second(this, [this.constant(0), this.constant(1)], high)?)
}

// ---- Divisions ----------------------------------------------------------------------------------

/// `(a * b) / b` is `a` if the product fits.
fn undo_product(this: &Folding<'_>, fits: IntegerOverflowFlags) -> Option<ValueId> {
    let (product, divisor) = (this.operand(0), this.operand(1));
    let mul = maker(this, product).and_then(|op| MulIOp::view(this.cx, op))?;
    if !mul.overflow_flags(this.cx).has(fits) {
        return None;
    }
    let (a, b) = (mul.lhs(), mul.rhs());
    if a == divisor { Some(b) } else { (b == divisor).then_some(a) }
}

/// A division, whose function gives `None` where there is no result or where it doesn't fit. If the
/// product of a multiplication with these flags is divided, it may be undone.
fn quotient(
    this: &Folding<'_>,
    fits: Option<IntegerOverflowFlags>,
    divide: impl Fn(&Int, &Int) -> Option<Int>,
) -> Option<Outcome> {
    if is_one(this, 1) {
        return Some(this.operand(0).into());
    }
    if let Some(value) = fits.and_then(|fits| undo_product(this, fits)) {
        return Some(value.into());
    }
    known(ints(this, divide))
}

fn divui(this: This<'_, '_>) -> Option<Outcome> {
    quotient(this, Some(IntegerOverflowFlags::NUW), Int::div_unsigned)
}

fn divsi(this: This<'_, '_>) -> Option<Outcome> {
    quotient(this, Some(IntegerOverflowFlags::NSW), Int::div_signed)
}

fn ceildivui(this: This<'_, '_>) -> Option<Outcome> {
    quotient(this, None, |a, b| {
        let down = a.div_unsigned(b)?;
        let is_exact = a.rem_unsigned(b)?.is_zero();
        Some(if is_exact { down } else { down.add(&Int::from_u64(a.width(), 1)) })
    })
}

fn ceildivsi(this: This<'_, '_>) -> Option<Outcome> {
    quotient(this, None, |a, b| {
        if a.is_zero() && !b.is_zero() {
            return Some(a.clone());
        }
        // MLIR negates both on the way, which the least number doesn't allow.
        if a.is_min_signed() || b.is_min_signed() {
            return None;
        }
        let cut = a.div_signed(b)?;
        let goes_up = a.is_negative() == b.is_negative() && !a.rem_signed(b)?.is_zero();
        Some(if goes_up { cut.add(&Int::from_u64(a.width(), 1)) } else { cut })
    })
}

fn floordivsi(this: This<'_, '_>) -> Option<Outcome> {
    quotient(this, None, |a, b| {
        let cut = a.div_signed(b)?;
        let goes_down = a.is_negative() != b.is_negative() && !a.rem_signed(b)?.is_zero();
        Some(if goes_down { cut.sub(&Int::from_u64(a.width(), 1)) } else { cut })
    })
}

fn remui(this: This<'_, '_>) -> Option<Outcome> {
    if is_one(this, 1) { known_zero(this) } else { known(ints(this, Int::rem_unsigned)) }
}

fn remsi(this: This<'_, '_>) -> Option<Outcome> {
    if is_one(this, 1) { known_zero(this) } else { known(ints(this, Int::rem_signed)) }
}

// ---- Bits ---------------------------------------------------------------------------------------

/// If a value is `x ^ -1`, the constant in it.
fn inverse_of(this: &Folding<'_>, value: ValueId, x: ValueId) -> Option<ValueId> {
    let xor = maker(this, value).and_then(|op| XOrIOp::view(this.cx, op))?;
    let ones = one::<Int>(this.cx, this.body.constant(this.cx, xor.rhs()))?;
    (xor.lhs() == x && ones.is_all_ones()).then(|| xor.rhs())
}

/// If one operand is the inverse of the other, the constant with all bits set.
fn all_ones_of_inverse(this: &Folding<'_>) -> Option<ValueId> {
    let (a, b) = (this.operand(0), this.operand(1));
    inverse_of(this, b, a).or_else(|| inverse_of(this, a, b))
}

fn andi(this: This<'_, '_>) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    if is_zero(this, 1) {
        return Some(b.into());
    }
    if int(this, 1).is_some_and(|value| value.is_all_ones()) {
        return Some(a.into());
    }
    if all_ones_of_inverse(this).is_some() {
        return known_zero(this);
    }
    // a & (a & x)
    for (inner, other) in [(a, b), (b, a)] {
        let and = maker(this, inner).and_then(|op| AndIOp::view(this.cx, op));
        if and.is_some_and(|and| other == and.lhs() || other == and.rhs()) {
            return Some(inner.into());
        }
    }
    known(ints(this, |a, b| Some(a.and(b))))
}

fn ori(this: This<'_, '_>) -> Option<Outcome> {
    let value = int(this, 1);
    if value.as_ref().is_some_and(Int::is_zero) {
        return Some(this.operand(0).into());
    }
    if value.is_some_and(|value| value.is_all_ones()) {
        return known(this.constant(1));
    }
    if let Some(ones) = all_ones_of_inverse(this) {
        return Some(ones.into());
    }
    known(ints(this, |a, b| Some(a.or(b))))
}

fn xori(this: This<'_, '_>) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    if is_zero(this, 1) {
        return Some(a.into());
    }
    if a == b {
        return known_zero(this);
    }
    // (x ^ b) ^ b, with the operands of each in either order
    for (inner, other) in [(a, b), (b, a)] {
        let xor = maker(this, inner).and_then(|op| XOrIOp::view(this.cx, op));
        match xor.map(|xor| (xor.lhs(), xor.rhs())) {
            Some((x, same)) if same == other => return Some(x.into()),
            Some((same, x)) if same == other => return Some(x.into()),
            _ => {}
        }
    }
    known(ints(this, |a, b| Some(a.xor(b))))
}

/// Shifts. As in MLIR, only the last element's distance has to be right. One that is too large has
/// no meaning, so any result is right for it.
fn shift(this: &Folding<'_>, shift: impl Fn(&Int, &Int) -> Int) -> Option<Outcome> {
    if is_zero(this, 1) {
        return Some(this.operand(0).into());
    }
    let mut is_right = false;
    let shifted = ints(this, |a, by| {
        is_right = by.as_u64().is_some_and(|by| by < a.width().into());
        Some(shift(a, by))
    });
    known(shifted.filter(|_| is_right))
}

fn shli(this: This<'_, '_>) -> Option<Outcome> {
    shift(this, |a, by| a.shl(by).unwrap_or_else(|| Int::new(a.width(), 0)))
}

fn shrui(this: This<'_, '_>) -> Option<Outcome> {
    shift(this, |a, by| a.shr_unsigned(by).unwrap_or_else(|| Int::new(a.width(), 0)))
}

fn shrsi(this: This<'_, '_>) -> Option<Outcome> {
    let sign = |a: &Int| Int::new(a.width(), if a.is_negative() { -1 } else { 0 });
    shift(this, |a, by| a.shr_signed(by).unwrap_or_else(|| sign(a)))
}

// ---- The larger and the smaller -----------------------------------------------------------------

/// The larger or smaller of two whole numbers. `neutral` never wins, and `greatest` always does.
fn extreme(
    this: &Folding<'_>,
    greatest: impl Fn(&Int) -> bool,
    neutral: impl Fn(&Int) -> bool,
    first_wins: impl Fn(&Int, &Int) -> bool,
) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    let value = int(this, 1);
    if a == b || value.as_ref().is_some_and(greatest) {
        return Some(b.into());
    }
    if value.as_ref().is_some_and(neutral) {
        return Some(a.into());
    }
    known(ints(this, |a, b| Some(if first_wins(a, b) { a.clone() } else { b.clone() })))
}

fn maxsi(this: This<'_, '_>) -> Option<Outcome> {
    let wins = |a: &Int, b: &Int| a.cmp_signed(b) == Ordering::Greater;
    extreme(this, Int::is_max_signed, Int::is_min_signed, wins)
}

fn maxui(this: This<'_, '_>) -> Option<Outcome> {
    let wins = |a: &Int, b: &Int| a.cmp_unsigned(b) == Ordering::Greater;
    extreme(this, Int::is_all_ones, Int::is_zero, wins)
}

fn minsi(this: This<'_, '_>) -> Option<Outcome> {
    let wins = |a: &Int, b: &Int| a.cmp_signed(b) == Ordering::Less;
    extreme(this, Int::is_min_signed, Int::is_max_signed, wins)
}

fn minui(this: This<'_, '_>) -> Option<Outcome> {
    let wins = |a: &Int, b: &Int| a.cmp_unsigned(b) == Ordering::Less;
    extreme(this, Int::is_zero, Int::is_all_ones, wins)
}

/// The larger or smaller of two floating-point numbers. `neutral` never wins.
fn float_extreme(
    this: &Folding<'_>,
    neutral: impl Fn(Float) -> bool,
    choose: impl Fn(Float, Float) -> Float,
) -> Option<Outcome> {
    let (a, b) = (this.operand(0), this.operand(1));
    if a == b {
        return Some(b.into());
    }
    if float(this, 1).is_some_and(neutral) {
        return Some(a.into());
    }
    known(floats(this, |a, b| Some(choose(a, b))))
}

fn maximumf(this: This<'_, '_>) -> Option<Outcome> {
    float_extreme(this, |b| b.is_infinite() && b.is_negative(), Float::maximum)
}

fn minimumf(this: This<'_, '_>) -> Option<Outcome> {
    float_extreme(this, |b| b.is_infinite() && !b.is_negative(), Float::minimum)
}

fn maxnumf(this: This<'_, '_>) -> Option<Outcome> {
    float_extreme(this, Float::is_nan, Float::max_number)
}

fn minnumf(this: This<'_, '_>) -> Option<Outcome> {
    float_extreme(this, Float::is_nan, Float::min_number)
}

// ---- Floating-point numbers ---------------------------------------------------------------------

fn round(this: &Folding<'_>) -> Round {
    let mode = this.this().case(this.cx, "roundingmode").and_then(RoundingMode::from_number);
    match mode {
        None | Some(RoundingMode::ToNearestEven) => Round::NearestTiesToEven,
        Some(RoundingMode::Downward) => Round::TowardNegative,
        Some(RoundingMode::Upward) => Round::TowardPositive,
        Some(RoundingMode::TowardZero) => Round::TowardZero,
        Some(RoundingMode::ToNearestAway) => Round::NearestTiesToAway,
    }
}

fn compute(this: &Folding<'_>, op: FloatOp) -> Option<Outcome> {
    let round = round(this);
    known(floats(this, |a, b| a.compute(op, b, round)))
}

/// Whether adding a zero changes nothing. MLIR always says yes, but 0 + -0 is -0 when it is rounded
/// downward.
fn zero_is_neutral(this: &Folding<'_>) -> bool {
    round(this) != Round::TowardNegative
}

fn addf(this: This<'_, '_>) -> Option<Outcome> {
    if is_float(this, 1, -0.0) && zero_is_neutral(this) {
        return Some(this.operand(0).into());
    }
    compute(this, FloatOp::Add)
}

fn subf(this: This<'_, '_>) -> Option<Outcome> {
    if is_float(this, 1, 0.0) && zero_is_neutral(this) {
        return Some(this.operand(0).into());
    }
    compute(this, FloatOp::Sub)
}

fn mulf(this: This<'_, '_>) -> Option<Outcome> {
    if is_float(this, 1, 1.0) {
        return Some(this.operand(0).into());
    }
    let flags = FastMathFlags(this.this().case(this.cx, "fastmath").unwrap_or(0));
    let zero_wins = flags.has(FastMathFlags(FastMathFlags::NNAN.0 | FastMathFlags::NSZ.0));
    if zero_wins && float(this, 1).is_some_and(Float::is_zero) {
        return Some(this.operand(1).into());
    }
    compute(this, FloatOp::Mul)
}

fn divf(this: This<'_, '_>) -> Option<Outcome> {
    if is_float(this, 1, 1.0) {
        return Some(this.operand(0).into());
    }
    compute(this, FloatOp::Div)
}

fn remf(this: This<'_, '_>) -> Option<Outcome> {
    compute(this, FloatOp::Rem)
}

fn negf(this: This<'_, '_>) -> Option<Outcome> {
    let value = this.operand(0);
    if let Some(inner) = maker(this, value).and_then(|op| NegFOp::view(this.cx, op)) {
        return Some(inner.operand().into());
    }
    let negated = |a: &Float| Some(a.negated());
    known(unary(this.cx, this.constant(0), this.result_type(), negated))
}

fn flush_denormals(this: This<'_, '_>) -> Option<Outcome> {
    let value = this.operand(0);
    if maker(this, value).and_then(|op| FlushDenormalsOp::view(this.cx, op)).is_some() {
        return Some(value.into());
    }
    let flush = |a: &Float| {
        let zero = Float::from_f64(a.kind(), if a.is_negative() { -0.0 } else { 0.0 });
        Some(if a.is_denormal() { zero } else { *a })
    };
    known(unary(this.cx, this.constant(0), this.result_type(), flush))
}

// ---- Casts --------------------------------------------------------------------------------------

/// Casts the operand of the operation that makes the operand.
fn skip_one(this: &mut Folding<'_>) -> Outcome {
    let inner = this.body.maker(this.operand(0)).expect("the caller looked at it");
    let source = this.body.operand(inner, 0);
    this.body.set_operand(this.op, 0, source);
    Outcome::Changed
}

fn cast_int(this: &Folding<'_>, cast: impl Fn(&Int, u32) -> Int) -> Option<Attr> {
    let width = result_width(this)?;
    unary(this.cx, this.constant(0), this.result_type(), |a| Some(cast(a, width)))
}

fn extui(this: This<'_, '_>) -> Option<Outcome> {
    if maker(this, this.operand(0)).and_then(|op| ExtUIOp::view(this.cx, op)).is_some() {
        return Some(skip_one(this));
    }
    known(cast_int(this, Int::zero_extend_or_cut))
}

fn extsi(this: This<'_, '_>) -> Option<Outcome> {
    if maker(this, this.operand(0)).and_then(|op| ExtSIOp::view(this.cx, op)).is_some() {
        return Some(skip_one(this));
    }
    known(cast_int(this, Int::sign_extend_or_cut))
}

fn trunci(this: This<'_, '_>) -> Option<Outcome> {
    let cx = this.cx;
    let source = match maker(this, this.operand(0)).and_then(|op| Arith::view(cx, op)) {
        Some(Arith::ExtUI(ext)) => Some(ext.in_()),
        Some(Arith::ExtSI(ext)) => Some(ext.in_()),
        Some(Arith::TruncI(_)) => return Some(skip_one(this)),
        _ => None,
    };
    if let Some(source) = source {
        let from = cx.scalar_type(this.body.type_of(source));
        if cx.width(from) > result_width(this) {
            return Some(skip_one(this));
        }
        if from == result_element(this) {
            return Some(source.into());
        }
    }
    known(cast_int(this, Int::zero_extend_or_cut))
}

/// Casts a constant to another format, if that keeps the number as it is.
fn cast_float(this: &Folding<'_>, round: Round) -> Option<Outcome> {
    let to = result_kind(this)?;
    let cast = |a: &Float| {
        let (cast, loses) = a.convert(to, round);
        // Some formats have no infinity, no NaN with bits of its own, or no -0.
        let is_same = cast.is_infinite() == a.is_infinite()
            && cast.is_nan() == a.is_nan()
            && (!a.is_nan() || to.has_infinity() || !a.kind().has_infinity())
            && (!a.is_zero() || cast.is_negative() == a.is_negative());
        (is_same && !loses && !a.is_signaling()).then_some(cast)
    };
    known(unary(this.cx, this.constant(0), this.result_type(), cast))
}

fn extf(this: This<'_, '_>) -> Option<Outcome> {
    let cx = this.cx;
    let contracts = |op: OpRef<'_>| {
        FastMathFlags(op.case(cx, "fastmath").unwrap_or(0)).has(FastMathFlags::CONTRACT)
    };
    if let Some(trunc) = maker(this, this.operand(0)).and_then(|op| TruncFOp::view(cx, op)) {
        let source = trunc.in_();
        let is_back = this.body.type_of(source) == this.result_type();
        if is_back && contracts(trunc.0) && contracts(this.this()) {
            return Some(source.into());
        }
    }
    cast_float(this, Round::NearestTiesToEven)
}

fn truncf(this: This<'_, '_>) -> Option<Outcome> {
    let cx = this.cx;
    let ext = maker(this, this.operand(0)).and_then(|op| ExtFOp::view(cx, op));
    if let Some(source) = ext.map(ExtFOp::in_) {
        let from = this.body.type_of(source);
        let between = float_kind(cx, this.body.type_of(this.operand(0)))?;
        let (from_kind, to) = (float_kind(cx, from)?, result_kind(this)?);
        if from_kind.fits_in(between) && from_kind.bits() > to.bits() {
            return Some(skip_one(this));
        }
        if from_kind.fits_in(between) && from_kind == to {
            return Some(source.into());
        }
    }
    cast_float(this, round(this))
}

fn convertf(this: This<'_, '_>) -> Option<Outcome> {
    cast_float(this, round(this))
}

fn int_to_float(this: This<'_, '_>, signed: bool) -> Option<Outcome> {
    let kind = result_kind(this)?;
    let cast = |a: &Int| Float::from_int(kind, a, signed);
    known(unary(this.cx, this.constant(0), this.result_type(), cast))
}

fn float_to_int(this: This<'_, '_>, signed: bool) -> Option<Outcome> {
    let width = result_width(this)?;
    let cast = |a: &Float| a.to_int(width, signed);
    known(unary(this.cx, this.constant(0), this.result_type(), cast))
}

fn index_cast(this: This<'_, '_>) -> Option<Outcome> {
    if let Some(cast) = cast_int(this, Int::sign_extend_or_cut) {
        return Some(cast.into());
    }
    let inner = maker(this, this.operand(0)).and_then(|op| IndexCastOp::view(this.cx, op))?;
    back_to_same(this, inner.in_())
}

fn index_castui(this: This<'_, '_>) -> Option<Outcome> {
    if let Some(cast) = cast_int(this, Int::zero_extend_or_cut) {
        return Some(cast.into());
    }
    let inner = maker(this, this.operand(0)).and_then(|op| IndexCastUIOp::view(this.cx, op))?;
    back_to_same(this, inner.in_())
}

/// A cast to another type and back gives the same number, if the type between isn't narrower.
fn back_to_same(this: &Folding<'_>, source: ValueId) -> Option<Outcome> {
    let from = this.body.type_of(source);
    let width = |ty| this.cx.width(this.cx.scalar_type(ty));
    let keeps_all = width(this.body.type_of(this.operand(0))) >= width(from);
    (from == this.result_type() && keeps_all).then(|| source.into())
}

fn bitcast(this: This<'_, '_>) -> Option<Outcome> {
    let (cx, ty) = (this.cx, this.result_type());
    let operand = this.constant(0)?;
    if let AttrData::Dense { ty: from, bytes } = cx.attr_data(operand) {
        let to = cx.with_element(*from, cx.scalar_type(ty));
        return Some(cx.dense(to, bytes.to_vec()).into());
    }
    if cx.element_type(ty).is_some() {
        return None;
    }
    if is_poison(cx, operand) {
        return Some(operand.into());
    }
    let bits = match cx.as_float(operand) {
        Some(value) => Int::from_u128(value.kind().bits(), value.bits()),
        None => cx.as_int(operand)?.clone(),
    };
    known(match float_kind(cx, ty) {
        Some(kind) => fill(cx, ty, Float::from_bits(kind, bits.low_u128())),
        None => fill(cx, ty, bits),
    })
}

// ---- Comparisons --------------------------------------------------------------------------------

impl CmpIPredicate {
    /// Compares two numbers.
    #[must_use]
    pub fn holds(self, a: &Int, b: &Int) -> bool {
        let (signed, unsigned) = (a.cmp_signed(b), a.cmp_unsigned(b));
        match self {
            Self::Eq => signed.is_eq(),
            Self::Ne => signed.is_ne(),
            Self::Slt => signed.is_lt(),
            Self::Sle => signed.is_le(),
            Self::Sgt => signed.is_gt(),
            Self::Sge => signed.is_ge(),
            Self::Ult => unsigned.is_lt(),
            Self::Ule => unsigned.is_le(),
            Self::Ugt => unsigned.is_gt(),
            Self::Uge => unsigned.is_ge(),
        }
    }
    /// Whether it holds for two equal numbers.
    #[must_use]
    pub fn holds_for_equal(self) -> bool {
        matches!(self, Self::Eq | Self::Sle | Self::Sge | Self::Ule | Self::Uge)
    }
    /// The one that holds exactly when this one doesn't.
    #[must_use]
    pub fn inverted(self) -> Self {
        match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Slt => Self::Sge,
            Self::Sle => Self::Sgt,
            Self::Sgt => Self::Sle,
            Self::Sge => Self::Slt,
            Self::Ult => Self::Uge,
            Self::Ule => Self::Ugt,
            Self::Ugt => Self::Ule,
            Self::Uge => Self::Ult,
        }
    }
    /// The one that says the same with the operands swapped.
    #[must_use]
    pub fn swapped(self) -> Self {
        match self {
            Self::Eq | Self::Ne => self,
            Self::Slt => Self::Sgt,
            Self::Sle => Self::Sge,
            Self::Sgt => Self::Slt,
            Self::Sge => Self::Sle,
            Self::Ult => Self::Ugt,
            Self::Ule => Self::Uge,
            Self::Ugt => Self::Ult,
            Self::Uge => Self::Ule,
        }
    }
}

impl CmpFPredicate {
    /// Compares two numbers.
    #[must_use]
    pub fn holds(self, a: Float, b: Float) -> bool {
        let order = a.compare(b);
        let is = |test: fn(Ordering) -> bool| order.is_some_and(test);
        match self {
            Self::False => false,
            Self::Oeq => is(Ordering::is_eq),
            Self::Ogt => is(Ordering::is_gt),
            Self::Oge => is(Ordering::is_ge),
            Self::Olt => is(Ordering::is_lt),
            Self::Ole => is(Ordering::is_le),
            Self::One => is(Ordering::is_ne),
            Self::Ord => order.is_some(),
            Self::Ueq => order.is_none() || is(Ordering::is_eq),
            Self::Ugt => order.is_none() || is(Ordering::is_gt),
            Self::Uge => order.is_none() || is(Ordering::is_ge),
            Self::Ult => order.is_none() || is(Ordering::is_lt),
            Self::Ule => order.is_none() || is(Ordering::is_le),
            Self::Une => order.is_none() || is(Ordering::is_ne),
            Self::Uno => order.is_none(),
            Self::True => true,
        }
    }
}

fn predicate(this: &Folding<'_>) -> Option<CmpIPredicate> {
    this.this().case(this.cx, "predicate").and_then(CmpIPredicate::from_number)
}

fn cmpi(this: This<'_, '_>) -> Option<Outcome> {
    let cx = this.cx;
    let (a, b, predicate) = (this.operand(0), this.operand(1), predicate(this)?);
    if a == b {
        return known(whole(cx, this.result_type(), predicate.holds_for_equal().into()));
    }
    if let Some(same) = compared_bit(this, predicate) {
        return Some(same.into());
    }
    if this.constant(0).is_some() && this.constant(1).is_none() {
        this.body.set_attr(cx, this.op, "predicate", predicate.swapped().attr(cx));
        this.body.set_operands(this.op, &[b, a]);
        return Some(Outcome::Changed);
    }
    // MLIR lets a comparison with poison on the left stay.
    let first = this.constant(0).filter(|&attr| !is_poison(cx, attr));
    first.and_then(|_| known(ints(this, |a, b| Some(flag(predicate.holds(a, b))))))
}

/// `x != 0` and `x == 1` are `x` for a single bit, and so is `ext(x) != 0`.
fn compared_bit(this: &Folding<'_>, predicate: CmpIPredicate) -> Option<ValueId> {
    let (cx, value) = (this.cx, this.operand(0));
    let is_bit = |value| cx.scalar_type(this.body.type_of(value)) == Type::I1;
    match predicate {
        CmpIPredicate::Ne if is_zero(this, 1) => {
            let ext = match maker(this, value).and_then(|op| Arith::view(cx, op)) {
                Some(Arith::ExtSI(ext)) => Some(ext.in_()),
                Some(Arith::ExtUI(ext)) => Some(ext.in_()),
                _ => None,
            };
            ext.into_iter().chain([value]).find(|&value| is_bit(value))
        }
        CmpIPredicate::Eq if is_one(this, 1) => Some(value).filter(|&value| is_bit(value)),
        _ => None,
    }
}

fn cmpf(this: This<'_, '_>) -> Option<Outcome> {
    let number = |at| this.constant(at).and_then(|attr| this.cx.as_float(attr));
    let (a, b) = (number(0), number(1));
    // If one isn't a number, it doesn't matter what the other one is.
    let nan = [a, b].into_iter().flatten().find(|value| value.is_nan());
    let (a, b) = nan.map(|nan| (nan, nan)).or_else(|| a.zip(b))?;
    let predicate = this.this().case(this.cx, "predicate").and_then(CmpFPredicate::from_number)?;
    known(whole(this.cx, Type::I1, predicate.holds(a, b).into()))
}

// ---- Selecting ----------------------------------------------------------------------------------

fn select(this: This<'_, '_>) -> Option<Outcome> {
    let (cx, condition) = (this.cx, this.operand(0));
    let (yes, no) = (this.operand(1), this.operand(2));
    let is_poison = |at| this.constant(at).is_some_and(|attr| is_poison(cx, attr));
    if yes == no || is_one(this, 0) {
        return Some(yes.into());
    }
    if is_zero(this, 0) || is_poison(1) {
        return Some(no.into());
    }
    if is_poison(2) {
        return Some(yes.into());
    }
    if this.result_type() == Type::I1 && is_one(this, 1) && is_zero(this, 2) {
        return Some(condition.into());
    }
    if let Some(chosen) = select_compared(this) {
        return Some(chosen.into());
    }
    known(select_each(this))
}

/// `a == b ? a : b` is always `b`.
fn select_compared(this: &Folding<'_>) -> Option<ValueId> {
    let cmp = maker(this, this.operand(0)).and_then(|op| CmpIOp::view(this.cx, op))?;
    let (yes, no, compared) = (this.operand(1), this.operand(2), (cmp.lhs(), cmp.rhs()));
    if compared != (yes, no) && compared != (no, yes) {
        return None;
    }
    match cmp.predicate(this.cx)? {
        CmpIPredicate::Eq => Some(no),
        CmpIPredicate::Ne => Some(yes),
        _ => None,
    }
}

/// Selects each element of three constants.
fn select_each(this: &Folding<'_>) -> Option<Attr> {
    let cx = this.cx;
    let dense = |at| match cx.attr_data(this.constant(at)?) {
        AttrData::Dense { ty, bytes } => Some((*ty, bytes)),
        _ => None,
    };
    let ((_, conditions), (ty, yes), (_, no)) = (dense(0)?, dense(1)?, dense(2)?);
    let size = cx.element_size(cx.scalar_type(ty))?;
    let chosen = conditions.iter().enumerate().flat_map(|(row, &condition)| {
        let from = if condition == 0 { no } else { yes };
        // If all elements are equal, there is only one.
        from.chunks(size).nth(if from.len() == size { 0 } else { row }).unwrap_or_default()
    });
    Some(cx.dense(ty, chosen.copied().collect()))
}
