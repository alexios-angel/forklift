//! Simpler forms for operations together with those that make their operands.
//!
//! The rules are those of `ArithCanonicalization.td` and of `ArithOps.cpp` in
//! `mlir/lib/Dialect/Arith/IR/` of LLVM 23.1.4. Where one of them changes what a program means, a
//! comment here says so.

use forklift_ir::Context;
use forklift_ir::body::{OpId, OpRef, OpState, ValueId};
use forklift_ir::data::{Attr, Type, TypeData};
use forklift_ir::float::Float;
use forklift_ir::int::Int;
use forklift_ir::location::Loc;
use forklift_ir::rewrite::{Pattern, Rewriter};
use num_bigint::{BigInt, Sign};

use crate::compare::int_compared_as_float;
use crate::folds::float_kind;
use crate::numbers::{one, zero};
use crate::ops::*;

type Rule = fn(&mut Rewriter<'_>, OpId) -> Option<()>;

/// The rules for one kind of operation: the name of each, and how many operations it looks at.
type Rules = (&'static str, &'static [(&'static str, u16, Rule)]);

const RULES: &[Rules] = &[
    (
        "addi",
        &[
            ("AddIAddConstant", 2, |rw, op| merge(rw, op, &ADD_ADD)),
            ("AddISubConstantRHS", 2, |rw, op| merge(rw, op, &ADD_SUB_RIGHT)),
            ("AddISubConstantLHS", 2, |rw, op| merge(rw, op, &ADD_SUB_LEFT)),
            ("AddIMulNegativeOneRhs", 2, |rw, op| add_negated(rw, op, 1)),
            ("AddIMulNegativeOneLhs", 2, |rw, op| add_negated(rw, op, 0)),
        ],
    ),
    (
        "addui_extended",
        &[("AddUIExtendedToAddI", 1, |rw, op| without_second(rw, op, AddIOp::make))],
    ),
    (
        "subui_extended",
        &[("SubUIExtendedToSubI", 1, |rw, op| without_second(rw, op, SubIOp::make))],
    ),
    (
        "subi",
        &[
            ("SubIRHSAddConstant", 2, |rw, op| merge(rw, op, &SUB_ADD)),
            ("SubILHSAddConstant", 2, |rw, op| merge(rw, op, &FROM_ADD)),
            ("SubIRHSSubConstantRHS", 2, |rw, op| merge(rw, op, &SUB_SUB_RIGHT)),
            ("SubIRHSSubConstantLHS", 2, |rw, op| merge(rw, op, &SUB_SUB_LEFT)),
            ("SubILHSSubConstantRHS", 2, |rw, op| merge(rw, op, &FROM_SUB_RIGHT)),
            ("SubILHSSubConstantLHS", 2, |rw, op| merge(rw, op, &FROM_SUB_LEFT)),
            ("SubISubILHSRHSLHS", 2, subtract_itself),
        ],
    ),
    ("muli", &[("MulIMulIConstant", 2, |rw, op| merge(rw, op, &MUL_MUL))]),
    (
        "mulsi_extended",
        &[
            ("MulSIExtendedToMulI", 1, |rw, op| without_second(rw, op, MulIOp::make)),
            ("MulSIExtendedRHSOne", 1, extended_by_one),
        ],
    ),
    (
        "mului_extended",
        &[("MulUIExtendedToMulI", 1, |rw, op| without_second(rw, op, MulIOp::make))],
    ),
    (
        "xori",
        &[
            ("XOrIXOrIConstant", 2, |rw, op| merge(rw, op, &XOR_XOR)),
            ("XOrINotCmpI", 2, invert_compared),
            ("XOrIOfExtUI", 3, |rw, op| bits_of_extui(rw, op, XOrIOp::make)),
            ("XOrIOfExtSI", 3, |rw, op| bits_of_extsi(rw, op, XOrIOp::make)),
        ],
    ),
    (
        "andi",
        &[
            ("AndIAndIConstant", 2, |rw, op| merge(rw, op, &AND_AND)),
            ("AndOfExtUI", 3, |rw, op| bits_of_extui(rw, op, AndIOp::make)),
            ("AndOfExtSI", 3, |rw, op| bits_of_extsi(rw, op, AndIOp::make)),
        ],
    ),
    (
        "ori",
        &[
            ("OrIOrIConstant", 2, |rw, op| merge(rw, op, &OR_OR)),
            ("OrOfExtUI", 3, |rw, op| bits_of_extui(rw, op, OrIOp::make)),
            ("OrOfExtSI", 3, |rw, op| bits_of_extsi(rw, op, OrIOp::make)),
        ],
    ),
    (
        "cmpi",
        &[
            ("CmpIExtSI", 3, |rw, op| compare_extended(rw, op, "arith.extsi")),
            ("CmpIExtUI", 3, |rw, op| compare_extended(rw, op, "arith.extui")),
        ],
    ),
    ("cmpf", &[("CmpFIntToFPConst", 1, compare_int_as_float)]),
    (
        "select",
        &[
            ("RedundantSelectFalse", 2, |rw, op| select_same_again(rw, op, 2)),
            ("RedundantSelectTrue", 2, |rw, op| select_same_again(rw, op, 1)),
            ("SelectNotCond", 2, select_inverted),
            ("SelectI1ToNot", 1, select_not),
            ("SelectCmpIToMinMax", 2, select_extreme),
            ("SelectToExtUI", 1, select_bit),
        ],
    ),
    ("extsi", &[("ExtSIOfExtUI", 2, |rw, op| recast(rw, op, "arith.extui", "arith.extui"))]),
    (
        "trunci",
        &[
            ("TruncIExtSIToExtSI", 2, |rw, op| extend_less(rw, op, "arith.extsi")),
            ("TruncIExtUIToExtUI", 2, |rw, op| extend_less(rw, op, "arith.extui")),
            ("TruncIShrSIToTrunciShrUI", 2, take_high_part),
        ],
    ),
    (
        "truncf",
        &[
            ("TruncFSIToFPToSIToFP", 2, |rw, op| convert_once(rw, op, true)),
            ("TruncFUIToFPToUIToFP", 2, |rw, op| convert_once(rw, op, false)),
        ],
    ),
    (
        "sitofp",
        &[
            ("SIToFPOfExtSI", 2, |rw, op| recast(rw, op, "arith.extsi", "arith.sitofp")),
            ("SIToFPOfExtUI", 2, |rw, op| recast(rw, op, "arith.extui", "arith.uitofp")),
        ],
    ),
    ("uitofp", &[("UIToFPOfExtUI", 2, |rw, op| recast(rw, op, "arith.extui", "arith.uitofp"))]),
    (
        "index_cast",
        &[("IndexCastOfExtSI", 2, |rw, op| recast(rw, op, "arith.extsi", "arith.index_cast"))],
    ),
    (
        "index_castui",
        &[("IndexCastUIOfExtUI", 2, |rw, op| recast(rw, op, "arith.extui", "arith.index_castui"))],
    ),
    (
        "bitcast",
        &[("BitcastOfBitcast", 2, |rw, op| recast(rw, op, "arith.bitcast", "arith.bitcast"))],
    ),
    ("subf", &[("SubFOfNegZero", 1, subtract_from_zero)]),
    ("mulf", &[("MulFOfNegF", 3, of_negated)]),
    ("divf", &[("DivFOfNegF", 3, of_negated)]),
];

/// The rules, by the short name of the operation that they are for.
pub fn patterns() -> impl Iterator<Item = (&'static str, Vec<Pattern>)> {
    RULES.iter().map(|&(op, rules)| {
        let root = format!("arith.{op}");
        let pattern =
            |&(name, looks_at, rule)| Pattern::new(name, &root, rule).with_benefit(looks_at);
        (op, rules.iter().map(pattern).collect())
    })
}

// ---- Looking at operations ----------------------------------------------------------------------

/// The operation with this name that makes an operand.
fn made_by<'a>(rw: &'a Rewriter<'_>, op: OpId, at: usize, name: &str) -> Option<OpRef<'a>> {
    let maker = rw.body.maker(rw.body.operand(op, at))?;
    Some(rw.op(maker)).filter(|maker| rw.cx.op_name(maker.name()) == name)
}

/// The number that a value always is, or each of its elements.
fn number(rw: &Rewriter<'_>, value: ValueId) -> Option<Int> {
    one(rw.cx, rw.body.constant(rw.cx, value))
}

/// The number that a value always is, unless it has elements.
fn single(rw: &Rewriter<'_>, value: ValueId) -> Option<Int> {
    rw.cx.as_int(rw.body.constant(rw.cx, value)?).cloned()
}

fn result_type(rw: &Rewriter<'_>, op: OpId) -> Type {
    rw.body.type_of(rw.body.result(op, 0))
}

fn width(cx: &Context, ty: Type) -> Option<u32> {
    // An `index` has no width that may be relied on here.
    let element = cx.scalar_type(ty);
    if element == Type::INDEX { None } else { cx.width(element) }
}

/// The location for what replaces several operations.
fn loc_of(rw: &Rewriter<'_>, ops: &[OpId]) -> Loc {
    let first = rw.body.loc(ops[0]);
    if ops.iter().all(|&op| rw.body.loc(op) == first) {
        return first;
    }
    let parts: Vec<Attr> = ops.iter().map(|&op| rw.body.loc(op).to_attr(rw.cx)).collect();
    Loc::attribute(rw.cx.fused(&parts, None))
}

/// Makes a constant, and gives its value.
fn constant(rw: &mut Rewriter<'_>, loc: Loc, ty: Type, value: Attr) -> ValueId {
    let op = rw.insert(ConstantOp::make(rw.cx, loc, ty, value));
    rw.body.result(op, 0)
}

/// Makes an operation, and gives its first result.
fn value(rw: &mut Rewriter<'_>, state: OpState) -> ValueId {
    let op = rw.insert(state);
    rw.body.result(op, 0)
}

type Make = fn(&Context, Loc, ValueId, ValueId, Type) -> OpState;

// ---- Two constants become one -------------------------------------------------------------------

/// How the inner constant `a` and the outer one `b` become one.
#[derive(Clone, Copy)]
enum Join {
    Add,
    /// `a - b`
    Sub,
    /// `b - a`
    From,
    Mul,
    And,
    Or,
    Xor,
}

/// `(x inner a) outer b` becomes `x new c`.
struct Merge {
    /// Which operand of the outer operation is the constant, and which one of the inner.
    outer_at: usize,
    inner: &'static str,
    inner_at: usize,
    join: Join,
    new: &'static str,
    /// Which operand of the new operation is the constant.
    new_at: usize,
    /// Whether the new operation has the overflow flags that both have.
    has_flags: bool,
}

const ADD_ADD: Merge = Merge {
    outer_at: 1,
    inner: "arith.addi",
    inner_at: 1,
    join: Join::Add,
    new: "arith.addi",
    new_at: 1,
    has_flags: true,
};
const ADD_SUB_RIGHT: Merge = Merge { inner: "arith.subi", join: Join::From, ..ADD_ADD };
const ADD_SUB_LEFT: Merge =
    Merge { inner: "arith.subi", inner_at: 0, new: "arith.subi", new_at: 0, ..ADD_ADD };
const SUB_ADD: Merge = Merge { join: Join::Sub, has_flags: false, ..ADD_ADD };
const FROM_ADD: Merge =
    Merge { outer_at: 0, join: Join::From, new: "arith.subi", new_at: 0, ..ADD_ADD };
const SUB_SUB_RIGHT: Merge = Merge { inner: "arith.subi", new: "arith.subi", ..ADD_ADD };
const SUB_SUB_LEFT: Merge = Merge { join: Join::Sub, ..ADD_SUB_LEFT };
const FROM_SUB_RIGHT: Merge = Merge { outer_at: 0, new_at: 0, ..SUB_SUB_RIGHT };
const FROM_SUB_LEFT: Merge = Merge { outer_at: 0, inner_at: 0, ..ADD_SUB_RIGHT };
const MUL_MUL: Merge = Merge { inner: "arith.muli", join: Join::Mul, new: "arith.muli", ..ADD_ADD };
const AND_AND: Merge =
    Merge { inner: "arith.andi", join: Join::And, new: "arith.andi", has_flags: false, ..ADD_ADD };
const OR_OR: Merge = Merge { inner: "arith.ori", join: Join::Or, new: "arith.ori", ..AND_AND };
const XOR_XOR: Merge = Merge { inner: "arith.xori", join: Join::Xor, new: "arith.xori", ..AND_AND };

impl Join {
    fn wrapped(self, a: &Int, b: &Int) -> Int {
        match self {
            Self::Add => a.add(b),
            Self::Sub => a.sub(b),
            Self::From => b.sub(a),
            Self::Mul => a.mul(b),
            Self::And => a.and(b),
            Self::Or => a.or(b),
            Self::Xor => a.xor(b),
        }
    }
    /// The sum, difference or product as it is without a limit.
    fn exact(self, a: &BigInt, b: &BigInt) -> BigInt {
        match self {
            Self::Sub => a - b,
            Self::From => b - a,
            Self::Mul => a * b,
            _ => a + b,
        }
    }
}

impl Merge {
    /// The overflow flags that are still true for the new operation.
    ///
    /// MLIR keeps all that both operations have. But for `i8`, `(x + 100) + 100` never overflows
    /// when `x` is -100, and `x + -56` does. So a flag goes if the new constant doesn't fit, unless
    /// one of the old operations would then always have overflowed.
    fn flags_kept(&self, both: i64, a: &Int, b: &Int) -> i64 {
        let signed = self.join.exact(&a.signed(), &b.signed());
        let unsigned = self.join.exact(&a.unsigned().into(), &b.unsigned().into());
        let fits_signed = signed == self.join.wrapped(a, b).signed();
        let is_sum = self.new == "arith.addi";
        let is_from = self.new_at == 0;
        let fits_unsigned = !(is_sum && unsigned.sign() == Sign::Minus
            || is_from && unsigned.bits() > a.width().into() && unsigned.sign() == Sign::Plus);
        let signed_flag = if fits_signed { IntegerOverflowFlags::NSW.0 } else { 0 };
        let unsigned_flag = if fits_unsigned { IntegerOverflowFlags::NUW.0 } else { 0 };
        both & (signed_flag | unsigned_flag)
    }
}

fn merge(rw: &mut Rewriter<'_>, op: OpId, rule: &Merge) -> Option<()> {
    let cx = rw.cx;
    let b = single(rw, rw.body.operand(op, rule.outer_at))?;
    let inner = made_by(rw, op, 1 - rule.outer_at, rule.inner)?;
    let a = single(rw, inner.operand(rule.inner_at))?;
    let (inner, x) = (inner.id, inner.operand(1 - rule.inner_at));

    let (loc, ty) = (loc_of(rw, &[op, inner]), result_type(rw, op));
    let c = constant(rw, loc, ty, cx.int_attr(ty, rule.join.wrapped(&a, &b)));
    let mut state = OpState::new(cx.name(rule.new), loc).results(&[ty]);
    state = state.operands(&if rule.new_at == 0 { [c, x] } else { [x, c] });
    if rule.has_flags {
        let kept = rule.flags_kept(flags_of_both(rw, op, inner), &a, &b);
        state = state.set(cx, "overflowFlags", IntegerOverflowFlags(kept).attr(cx));
    }
    rw.replace_with(op, state.with_defaults(cx));
    Some(())
}

/// The overflow flags that two operations have in common.
fn flags_of_both(rw: &Rewriter<'_>, a: OpId, b: OpId) -> i64 {
    let flags = |op| rw.op(op).case(rw.cx, "overflowFlags").unwrap_or(0);
    flags(a) & flags(b)
}

// ---- Sums and products --------------------------------------------------------------------------

/// `x + y * -1` is `x - y`. The product is the operand with this number.
fn add_negated(rw: &mut Rewriter<'_>, op: OpId, product: usize) -> Option<()> {
    let mul = made_by(rw, op, product, "arith.muli")?;
    number(rw, mul.operand(1)).filter(Int::is_all_ones)?;
    let (mul, y, x) = (mul.id, mul.operand(0), rw.body.operand(op, 1 - product));
    let state = SubIOp::make(rw.cx, loc_of(rw, &[op, mul]), x, y, result_type(rw, op));
    rw.replace_with(op, state);
    Some(())
}

/// `(x - y) - x` is `0 - y`.
fn subtract_itself(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let (cx, ty) = (rw.cx, result_type(rw, op));
    let inner = made_by(rw, op, 0, "arith.subi")?;
    if inner.operand(0) != rw.body.operand(op, 1) {
        return None;
    }
    let (inner, y) = (inner.id, inner.operand(1));
    let flags = IntegerOverflowFlags(flags_of_both(rw, op, inner));
    let (loc, nothing) = (loc_of(rw, &[op, inner]), zero(cx, ty)?);
    let nothing = constant(rw, loc, ty, nothing);
    let state = SubIOp::make(cx, loc, nothing, y, ty);
    rw.replace_with(op, state.set(cx, "overflowFlags", flags.attr(cx)));
    Some(())
}

/// If nothing uses the carry or the high half, the plain operation is enough.
fn without_second(rw: &mut Rewriter<'_>, op: OpId, make: Make) -> Option<()> {
    if !rw.body.is_unused(rw.body.result(op, 1)) {
        return None;
    }
    let (x, y) = (rw.body.operand(op, 0), rw.body.operand(op, 1));
    let state = make(rw.cx, rw.body.loc(op), x, y, result_type(rw, op));
    let plain = value(rw, state);
    rw.replace(op, &[plain, x]);
    Some(())
}

/// The high half of `x * 1` is the sign of `x` in all bits.
fn extended_by_one(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let (cx, ty) = (rw.cx, result_type(rw, op));
    let (x, loc) = (rw.body.operand(op, 0), rw.body.loc(op));
    // The 1 of a single bit is -1.
    number(rw, rw.body.operand(op, 1)).filter(|one| one.is_one() && !one.is_negative())?;
    let nothing = zero(cx, ty)?;
    let nothing = constant(rw, loc, ty, nothing);
    let bit = cx.with_element(ty, Type::I1);
    let is_less = CmpIOp::make(cx, loc, x, nothing, bit, CmpIPredicate::Slt.attr(cx));
    let is_less = value(rw, is_less);
    let sign = value(rw, ExtSIOp::make(cx, loc, is_less, ty));
    rw.replace(op, &[x, sign]);
    Some(())
}

// ---- Bits ---------------------------------------------------------------------------------------

/// `!(a < b)` is `a >= b`.
fn invert_compared(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    single(rw, rw.body.operand(op, 1)).filter(|value| value.width() == 1 && value.is_one())?;
    let cmp = made_by(rw, op, 0, "arith.cmpi")?;
    let cmp = CmpIOp::view(cx, cmp)?;
    let predicate = cmp.predicate(cx)?.inverted().attr(cx);
    let loc = loc_of(rw, &[op, cmp.0.id]);
    let state = CmpIOp::make(cx, loc, cmp.lhs(), cmp.rhs(), result_type(rw, op), predicate);
    rw.replace_with(op, state);
    Some(())
}

/// The operands of the two extensions that make the operands of an operation, if they have the same
/// type.
fn both_extended(rw: &Rewriter<'_>, op: OpId, ext: &str) -> Option<[OpId; 2]> {
    let (a, b) = (made_by(rw, op, 0, ext)?, made_by(rw, op, 1, ext)?);
    let is_same = rw.body.type_of(a.operand(0)) == rw.body.type_of(b.operand(0));
    is_same.then_some([a.id, b.id])
}

/// `ext(x) & ext(y)` is `ext(x & y)`. Gives what replaced the operation.
fn bits_of_ext(rw: &mut Rewriter<'_>, op: OpId, [a, b]: [OpId; 2], make: Make) -> OpId {
    let (x, y) = (rw.body.operand(a, 0), rw.body.operand(b, 0));
    let loc = loc_of(rw, &[op, a, b]);
    let state = make(rw.cx, loc, x, y, rw.body.type_of(x));
    let bits = value(rw, state);
    let ext = OpState::new(rw.body.name(a), loc).operands(&[bits]);
    rw.insert(ext.results(&[result_type(rw, op)]).with_defaults(rw.cx))
}

fn bits_of_extsi(rw: &mut Rewriter<'_>, op: OpId, make: Make) -> Option<()> {
    let both = both_extended(rw, op, "arith.extsi")?;
    let ext = bits_of_ext(rw, op, both, make);
    let result = rw.body.result(ext, 0);
    rw.replace(op, &[result]);
    Some(())
}

fn bits_of_extui(rw: &mut Rewriter<'_>, op: OpId, make: Make) -> Option<()> {
    let cx = rw.cx;
    let both = both_extended(rw, op, "arith.extui")?;
    let flags = both.map(|ext| rw.op(ext).attr(cx, "nonNeg"));
    // One operand without a sign bit is enough for `and`, the others need both.
    let is_and = cx.op_name(rw.body.name(op)) == "arith.andi";
    let flag = if is_and { flags[0].or(flags[1]) } else { flags[0].and(flags[1]) };
    let ext = bits_of_ext(rw, op, both, make);
    if let Some(flag) = flag {
        rw.modify(ext, |body| body.set_attr(cx, ext, "nonNeg", flag));
    }
    let result = rw.body.result(ext, 0);
    rw.replace(op, &[result]);
    Some(())
}

// ---- Comparisons --------------------------------------------------------------------------------

/// `ext(x) == ext(y)` is `x == y`.
fn compare_extended(rw: &mut Rewriter<'_>, op: OpId, ext: &str) -> Option<()> {
    let cx = rw.cx;
    let cmp = CmpIOp::view(cx, rw.op(op))?;
    let predicate = cmp.predicate(cx)?;
    if !matches!(predicate, CmpIPredicate::Eq | CmpIPredicate::Ne) {
        return None;
    }
    let [a, b] = both_extended(rw, op, ext)?;
    let (x, y) = (rw.body.operand(a, 0), rw.body.operand(b, 0));
    let loc = loc_of(rw, &[op, a, b]);
    let state = CmpIOp::make(cx, loc, x, y, result_type(rw, op), predicate.attr(cx));
    rw.replace_with(op, state);
    Some(())
}

/// The whole number that a floating-point number is made from, and whether it has a sign.
fn whole_number(rw: &Rewriter<'_>, value: ValueId) -> Option<(ValueId, bool)> {
    match Arith::view(rw.cx, rw.op(rw.body.maker(value)?))? {
        Arith::SIToFP(cast) => Some((cast.in_(), true)),
        Arith::UIToFP(cast) => Some((cast.in_(), false)),
        _ => None,
    }
}

/// Compares a whole number as such, not after it was made a floating-point number.
fn compare_int_as_float(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    let cmp = CmpFOp::view(cx, rw.op(op))?;
    let limit = cx.as_float(rw.body.constant(cx, cmp.rhs())?)?;
    let (source, signed) = whole_number(rw, cmp.lhs())?;
    let (ty, loc) = (rw.body.type_of(source), rw.body.loc(op));
    // A vector has no width: its elements can't have different limits.
    let state = match int_compared_as_float(cmp.predicate(cx)?, limit, cx.width(ty)?, signed)? {
        Ok((predicate, limit)) => {
            let limit = constant(rw, loc, ty, cx.int_attr(ty, limit));
            CmpIOp::make(cx, loc, source, limit, Type::I1, predicate.attr(cx))
        }
        Err(always) => ConstantOp::make(cx, loc, Type::I1, cx.int(Type::I1, always.into())),
    };
    rw.replace_with(op, state);
    Some(())
}

// ---- Selecting ----------------------------------------------------------------------------------

/// The value that a select gives for true, and the one for false.
fn choices(rw: &Rewriter<'_>, op: OpId) -> (ValueId, ValueId) {
    (rw.body.operand(op, 1), rw.body.operand(op, 2))
}

fn replace_select(rw: &mut Rewriter<'_>, op: OpId, inner: OpId, operands: [ValueId; 3]) {
    let [condition, yes, no] = operands;
    let loc = loc_of(rw, &[op, inner]);
    let state = SelectOp::make(rw.cx, loc, condition, yes, no, result_type(rw, op));
    rw.replace_with(op, state);
}

/// `c ? (c ? a : b) : d` is `c ? a : d`. The inner one is the operand with this number.
fn select_same_again(rw: &mut Rewriter<'_>, op: OpId, at: usize) -> Option<()> {
    let condition = rw.body.operand(op, 0);
    let inner = made_by(rw, op, at, "arith.select")?;
    if inner.operand(0) != condition {
        return None;
    }
    let (inner, chosen) = (inner.id, inner.operand(at));
    let (yes, no) = choices(rw, op);
    let (yes, no) = if at == 1 { (chosen, no) } else { (yes, chosen) };
    replace_select(rw, op, inner, [condition, yes, no]);
    Some(())
}

/// `!c ? a : b` is `c ? b : a`.
fn select_inverted(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let not = made_by(rw, op, 0, "arith.xori")?;
    number(rw, not.operand(1)).filter(Int::is_all_ones)?;
    let (not, condition) = (not.id, not.operand(0));
    let (yes, no) = choices(rw, op);
    replace_select(rw, op, not, [condition, no, yes]);
    Some(())
}

/// `c ? false : true` is `!c`.
fn select_not(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let ((yes, no), loc) = (choices(rw, op), rw.body.loc(op));
    let is = |value, wanted| {
        single(rw, value).is_some_and(|bit| bit.width() == 1 && bit.is_one() == wanted)
    };
    if !(is(yes, false) && is(no, true)) {
        return None;
    }
    let condition = rw.body.operand(op, 0);
    let one = constant(rw, loc, Type::I1, rw.cx.int(Type::I1, 1));
    rw.replace_with(op, XOrIOp::make(rw.cx, loc, condition, one, Type::I1));
    Some(())
}

/// `a < b ? a : b` is the smaller of the two.
fn select_extreme(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    use CmpIPredicate::{Sge, Sgt, Sle, Slt, Uge, Ugt, Ule, Ult};
    let cmp = CmpIOp::view(rw.cx, made_by(rw, op, 0, "arith.cmpi")?)?;
    let (a, b, predicate, cmp_op) = (cmp.lhs(), cmp.rhs(), cmp.predicate(rw.cx)?, cmp.0.id);
    let is_inverse = match choices(rw, op) {
        both if both == (a, b) => false,
        both if both == (b, a) => true,
        _ => return None,
    };
    let make: Make = match (predicate, is_inverse) {
        (Slt | Sle, false) | (Sgt | Sge, true) => MinSIOp::make,
        (Sgt | Sge, false) | (Slt | Sle, true) => MaxSIOp::make,
        (Ult | Ule, false) | (Ugt | Uge, true) => MinUIOp::make,
        (Ugt | Uge, false) | (Ult | Ule, true) => MaxUIOp::make,
        _ => return None,
    };
    let state = make(rw.cx, loc_of(rw, &[op, cmp_op]), a, b, result_type(rw, op));
    rw.replace_with(op, state);
    Some(())
}

/// `c ? 1 : 0` is `c` in more bits, and `c ? 0 : 1` is `!c`.
fn select_bit(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let (cx, ty, loc) = (rw.cx, result_type(rw, op), rw.body.loc(op));
    if ty == Type::I1 || !matches!(cx.type_data(ty), TypeData::Integer { .. }) {
        return None;
    }
    let (yes, no) = choices(rw, op);
    let (yes, no) = (single(rw, yes)?, single(rw, no)?);
    let mut condition = rw.body.operand(op, 0);
    if yes.is_zero() && no.is_one() {
        let one = constant(rw, loc, Type::I1, cx.int(Type::I1, 1));
        condition = value(rw, XOrIOp::make(cx, loc, condition, one, Type::I1));
    } else if !(yes.is_one() && no.is_zero()) {
        return None;
    }
    rw.replace_with(op, ExtUIOp::make(cx, loc, condition, ty));
    Some(())
}

// ---- Casts --------------------------------------------------------------------------------------

/// Replaces an operation and the cast that makes its operand by one cast, which keeps the mark for
/// numbers that aren't negative if the inner one has it.
fn cast_once(rw: &mut Rewriter<'_>, op: OpId, inner: OpId, new: &str) {
    let cx = rw.cx;
    let flag = rw.op(inner).attr(cx, "nonNeg");
    let source = rw.body.operand(inner, 0);
    let state = OpState::new(cx.name(new), loc_of(rw, &[op, inner]));
    let mut state = state.operands(&[source]).results(&[result_type(rw, op)]).with_defaults(cx);
    if let Some(flag) = flag {
        state = state.set(cx, "nonNeg", flag);
    }
    rw.replace_with(op, state);
}

fn recast(rw: &mut Rewriter<'_>, op: OpId, inner: &str, new: &str) -> Option<()> {
    let inner = made_by(rw, op, 0, inner)?.id;
    cast_once(rw, op, inner, new);
    Some(())
}

/// Extending far and then cutting is the same as extending less.
fn extend_less(rw: &mut Rewriter<'_>, op: OpId, ext: &str) -> Option<()> {
    let inner = made_by(rw, op, 0, ext)?;
    let width = |value| width(rw.cx, rw.body.type_of(value));
    let (from, far) = (width(inner.operand(0))?, width(inner.result(0))?);
    let to = width(rw.body.result(op, 0))?;
    if far <= to || to <= from {
        return None;
    }
    let inner = inner.id;
    cast_once(rw, op, inner, ext);
    Some(())
}

/// If only the high part of a number is kept, it doesn't matter what is shifted in before it.
fn take_high_part(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    let shift = ShRSIOp::view(cx, made_by(rw, op, 0, "arith.shrsi")?)?;
    let distance = rw.body.constant(cx, shift.rhs())?;
    let kept = width(cx, result_type(rw, op))?;
    let dropped = width(cx, rw.body.type_of(shift.lhs()))?.checked_sub(kept)?;
    one::<Int>(cx, Some(distance)).filter(|by| by.as_u64() == Some(dropped.into()))?;

    let shift = shift.0.id;
    let loc = loc_of(rw, &[op, shift]);
    let high = shift_in_zeros(rw, shift, distance, loc);
    // MLIR keeps `nsw` too. But a negative number becomes a large one that doesn't fit then.
    let flags = rw.op(op).case(cx, "overflowFlags").unwrap_or(0) & IntegerOverflowFlags::NUW.0;
    let state = TruncIOp::make(cx, loc, high, result_type(rw, op));
    rw.replace_with(op, state.set(cx, "overflowFlags", IntegerOverflowFlags(flags).attr(cx)));
    Some(())
}

/// Shifts to the right as another operation does, but puts zeros in front and no signs.
fn shift_in_zeros(rw: &mut Rewriter<'_>, shift: OpId, distance: Attr, loc: Loc) -> ValueId {
    let (cx, x, ty) = (rw.cx, rw.body.operand(shift, 0), result_type(rw, shift));
    let by = constant(rw, loc, ty, distance);
    let state = ShRUIOp::make(cx, loc, x, by, ty);
    let state = match rw.op(shift).attr(cx, "isExact") {
        Some(exact) => state.set(cx, "isExact", exact),
        None => state,
    };
    value(rw, state)
}

/// A whole number that becomes a wide and then a narrow float can become the narrow one directly.
///
/// MLIR always does this. But if the wide format rounds, the number is rounded twice, and that can
/// give another result than once.
fn convert_once(rw: &mut Rewriter<'_>, op: OpId, signed: bool) -> Option<()> {
    let cx = rw.cx;
    if rw.op(op).attr(cx, "roundingmode").is_some() {
        return None;
    }
    let name = if signed { "arith.sitofp" } else { "arith.uitofp" };
    let inner = made_by(rw, op, 0, name)?;
    let bits = width(cx, rw.body.type_of(inner.operand(0)))?;
    let between = float_kind(cx, rw.body.type_of(inner.result(0)))?;
    // The least signed number is a power of two, so its last digits are zeros.
    let digits = if signed { bits.saturating_sub(1) } else { bits };
    let fits = digits <= between.digits()
        && i32::try_from(digits).is_ok_and(|digits| digits <= between.exponents().1);
    let inner = inner.id;
    fits.then(|| cast_once(rw, op, inner, name))
}

// ---- Floating-point numbers ---------------------------------------------------------------------

/// `-0.0 - x` is `-x`.
fn subtract_from_zero(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    let sub = SubFOp::view(cx, rw.op(op))?;
    let first: Float = one(cx, rw.body.constant(cx, sub.lhs()))?;
    if !first.is_zero() || !first.is_negative() || sub.roundingmode(cx).is_some() {
        return None;
    }
    let state = NegFOp::make(cx, sub.0.loc(), sub.rhs(), result_type(rw, op));
    let state = state.set(cx, "fastmath", sub.fastmath(cx).attr(cx));
    rw.replace_with(op, state);
    Some(())
}

/// `-x * -y` is `x * y`, and so is a quotient.
fn of_negated(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    if rw.op(op).attr(cx, "roundingmode").is_some() {
        return None;
    }
    let [a, b] = both_extended(rw, op, "arith.negf")?;
    let (x, y) = (rw.body.operand(a, 0), rw.body.operand(b, 0));
    let flags = FastMathFlags(rw.op(op).case(cx, "fastmath").unwrap_or(0)).attr(cx);
    let state = OpState::new(rw.body.name(op), loc_of(rw, &[op, a, b])).operands(&[x, y]);
    let state = state.results(&[result_type(rw, op)]).set(cx, "fastmath", flags);
    rw.replace_with(op, state.with_defaults(cx));
    Some(())
}

/// Makes an `arith.constant`, or a `ub.poison` for poison.
pub fn materialize(rw: &mut Rewriter<'_>, value: Attr, ty: Type, loc: Loc) -> Option<OpId> {
    if let Some(poison) = forklift_ub::constant(rw, value, ty, loc) {
        return Some(poison);
    }
    is_buildable(rw.cx, value, ty).then(|| rw.insert(ConstantOp::make(rw.cx, loc, ty, value)))
}

fn is_buildable(cx: &Context, value: Attr, ty: Type) -> bool {
    use forklift_ir::data::{AttrData, Sign};
    let is_signless = match cx.type_data(cx.scalar_type(ty)) {
        TypeData::Integer { sign, .. } => *sign == Sign::None,
        _ => true,
    };
    let is_number = matches!(
        cx.attr_data(value),
        AttrData::Integer { .. }
            | AttrData::Float { .. }
            | AttrData::Dense { .. }
            | AttrData::DenseStrings { .. }
            | AttrData::Sparse { .. }
            | AttrData::Resource { .. }
    );
    is_signless && is_number && cx.attr_type(value) == Some(ty)
}
