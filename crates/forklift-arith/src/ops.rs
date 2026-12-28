//! The operations of the `arith` dialect. forklift-declare wrote this from arith.toml, so don't
//! edit it: see crates/forklift-declare/import.sh.
//!
//! An operation that passed the checks has all its parts. One that didn't can lack one, and
//! asking for it may panic.

#![allow(clippy::too_many_arguments, clippy::too_many_lines)]

use std::any::TypeId;

#[allow(unused_imports)]
use forklift_ir::Context;
#[allow(unused_imports)]
use forklift_ir::body::{BlockId, OpRef, OpState, RegionId, ValueId};
#[allow(unused_imports)]
use forklift_ir::data::{Attr, Type};
use forklift_ir::declare::load;
use forklift_ir::dialect::Dialect;
use forklift_ir::location::Loc;

/// Reads the declarations.
pub(crate) fn declarations() -> Dialect {
    let mut dialect = load(include_str!("arith.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<Arith<'static>>());
    dialect
}

/// An operation of the `arith` dialect.
#[derive(Clone, Copy)]
pub enum Arith<'a> {
    /// `arith.addf`: floating point addition operation.
    AddF(AddFOp<'a>),
    /// `arith.addi`: integer addition operation.
    AddI(AddIOp<'a>),
    /// `arith.addui_extended`: extended unsigned integer addition operation returning sum and overflow bit.
    AddUIExtended(AddUIExtendedOp<'a>),
    /// `arith.andi`: integer binary and.
    AndI(AndIOp<'a>),
    /// `arith.bitcast`: bitcast between values of equal bit width.
    Bitcast(BitcastOp<'a>),
    /// `arith.ceildivsi`: signed ceil integer division operation.
    CeilDivSI(CeilDivSIOp<'a>),
    /// `arith.ceildivui`: unsigned ceil integer division operation.
    CeilDivUI(CeilDivUIOp<'a>),
    /// `arith.cmpf`: floating-point comparison operation.
    CmpF(CmpFOp<'a>),
    /// `arith.cmpi`: integer comparison operation.
    CmpI(CmpIOp<'a>),
    /// `arith.constant`: integer or floating point constant.
    Constant(ConstantOp<'a>),
    /// `arith.convertf`: cast between floating-point types of the same bitwidth.
    ConvertF(ConvertFOp<'a>),
    /// `arith.divf`: floating point division operation.
    DivF(DivFOp<'a>),
    /// `arith.divsi`: signed integer division operation.
    DivSI(DivSIOp<'a>),
    /// `arith.divui`: unsigned integer division operation.
    DivUI(DivUIOp<'a>),
    /// `arith.extf`: cast from floating-point to wider floating-point.
    ExtF(ExtFOp<'a>),
    /// `arith.extsi`: integer sign extension operation.
    ExtSI(ExtSIOp<'a>),
    /// `arith.extui`: integer zero extension operation.
    ExtUI(ExtUIOp<'a>),
    /// `arith.floordivsi`: signed floor integer division operation.
    FloorDivSI(FloorDivSIOp<'a>),
    /// `arith.flush_denormals`: flush denormal floating-point values to zero.
    FlushDenormals(FlushDenormalsOp<'a>),
    /// `arith.fptosi`: cast from floating-point type to integer type.
    FPToSI(FPToSIOp<'a>),
    /// `arith.fptoui`: cast from floating-point type to integer type.
    FPToUI(FPToUIOp<'a>),
    /// `arith.index_cast`: cast between index and integer types.
    IndexCast(IndexCastOp<'a>),
    /// `arith.index_castui`: unsigned cast between index and integer types.
    IndexCastUI(IndexCastUIOp<'a>),
    /// `arith.maximumf`: floating-point maximum operation.
    MaximumF(MaximumFOp<'a>),
    /// `arith.maxnumf`: floating-point maximum operation.
    MaxNumF(MaxNumFOp<'a>),
    /// `arith.maxsi`: signed integer maximum operation.
    MaxSI(MaxSIOp<'a>),
    /// `arith.maxui`: unsigned integer maximum operation.
    MaxUI(MaxUIOp<'a>),
    /// `arith.minimumf`: floating-point minimum operation.
    MinimumF(MinimumFOp<'a>),
    /// `arith.minnumf`: floating-point minimum operation.
    MinNumF(MinNumFOp<'a>),
    /// `arith.minsi`: signed integer minimum operation.
    MinSI(MinSIOp<'a>),
    /// `arith.minui`: unsigned integer minimum operation.
    MinUI(MinUIOp<'a>),
    /// `arith.mulf`: floating point multiplication operation.
    MulF(MulFOp<'a>),
    /// `arith.muli`: Integer multiplication operation.
    MulI(MulIOp<'a>),
    /// `arith.mulsi_extended`: extended signed integer multiplication operation.
    MulSIExtended(MulSIExtendedOp<'a>),
    /// `arith.mului_extended`: extended unsigned integer multiplication operation.
    MulUIExtended(MulUIExtendedOp<'a>),
    /// `arith.negf`: floating point negation.
    NegF(NegFOp<'a>),
    /// `arith.ori`: integer binary or.
    OrI(OrIOp<'a>),
    /// `arith.remf`: floating point division remainder operation.
    RemF(RemFOp<'a>),
    /// `arith.remsi`: signed integer division remainder operation.
    RemSI(RemSIOp<'a>),
    /// `arith.remui`: unsigned integer division remainder operation.
    RemUI(RemUIOp<'a>),
    /// `arith.scaling_extf`: Upcasts input floats using provided scales values following OCP MXFP Spec.
    ScalingExtF(ScalingExtFOp<'a>),
    /// `arith.scaling_truncf`: Downcasts input floating point values using provided scales values following OCP MXFP Spec.
    ScalingTruncF(ScalingTruncFOp<'a>),
    /// `arith.select`: select operation.
    Select(SelectOp<'a>),
    /// `arith.shli`: integer left-shift.
    ShLI(ShLIOp<'a>),
    /// `arith.shrsi`: signed integer right-shift.
    ShRSI(ShRSIOp<'a>),
    /// `arith.shrui`: unsigned integer right-shift.
    ShRUI(ShRUIOp<'a>),
    /// `arith.sitofp`: cast from integer type to floating-point.
    SIToFP(SIToFPOp<'a>),
    /// `arith.subf`: floating point subtraction operation.
    SubF(SubFOp<'a>),
    /// `arith.subi`: Integer subtraction operation.
    SubI(SubIOp<'a>),
    /// `arith.subui_extended`: extended unsigned integer subtraction operation returning difference and borrow bit.
    SubUIExtended(SubUIExtendedOp<'a>),
    /// `arith.truncf`: cast from floating-point to narrower floating-point.
    TruncF(TruncFOp<'a>),
    /// `arith.trunci`: integer truncation operation.
    TruncI(TruncIOp<'a>),
    /// `arith.uitofp`: cast from unsigned integer type to floating-point.
    UIToFP(UIToFPOp<'a>),
    /// `arith.xori`: integer binary xor.
    XOrI(XOrIOp<'a>),
}

impl<'a> Arith<'a> {
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        Some(match cx.place_in(TypeId::of::<Arith<'static>>(), op.name())? {
            0 => Self::AddF(AddFOp(op)),
            1 => Self::AddI(AddIOp(op)),
            2 => Self::AddUIExtended(AddUIExtendedOp(op)),
            3 => Self::AndI(AndIOp(op)),
            4 => Self::Bitcast(BitcastOp(op)),
            5 => Self::CeilDivSI(CeilDivSIOp(op)),
            6 => Self::CeilDivUI(CeilDivUIOp(op)),
            7 => Self::CmpF(CmpFOp(op)),
            8 => Self::CmpI(CmpIOp(op)),
            9 => Self::Constant(ConstantOp(op)),
            10 => Self::ConvertF(ConvertFOp(op)),
            11 => Self::DivF(DivFOp(op)),
            12 => Self::DivSI(DivSIOp(op)),
            13 => Self::DivUI(DivUIOp(op)),
            14 => Self::ExtF(ExtFOp(op)),
            15 => Self::ExtSI(ExtSIOp(op)),
            16 => Self::ExtUI(ExtUIOp(op)),
            17 => Self::FloorDivSI(FloorDivSIOp(op)),
            18 => Self::FlushDenormals(FlushDenormalsOp(op)),
            19 => Self::FPToSI(FPToSIOp(op)),
            20 => Self::FPToUI(FPToUIOp(op)),
            21 => Self::IndexCast(IndexCastOp(op)),
            22 => Self::IndexCastUI(IndexCastUIOp(op)),
            23 => Self::MaximumF(MaximumFOp(op)),
            24 => Self::MaxNumF(MaxNumFOp(op)),
            25 => Self::MaxSI(MaxSIOp(op)),
            26 => Self::MaxUI(MaxUIOp(op)),
            27 => Self::MinimumF(MinimumFOp(op)),
            28 => Self::MinNumF(MinNumFOp(op)),
            29 => Self::MinSI(MinSIOp(op)),
            30 => Self::MinUI(MinUIOp(op)),
            31 => Self::MulF(MulFOp(op)),
            32 => Self::MulI(MulIOp(op)),
            33 => Self::MulSIExtended(MulSIExtendedOp(op)),
            34 => Self::MulUIExtended(MulUIExtendedOp(op)),
            35 => Self::NegF(NegFOp(op)),
            36 => Self::OrI(OrIOp(op)),
            37 => Self::RemF(RemFOp(op)),
            38 => Self::RemSI(RemSIOp(op)),
            39 => Self::RemUI(RemUIOp(op)),
            40 => Self::ScalingExtF(ScalingExtFOp(op)),
            41 => Self::ScalingTruncF(ScalingTruncFOp(op)),
            42 => Self::Select(SelectOp(op)),
            43 => Self::ShLI(ShLIOp(op)),
            44 => Self::ShRSI(ShRSIOp(op)),
            45 => Self::ShRUI(ShRUIOp(op)),
            46 => Self::SIToFP(SIToFPOp(op)),
            47 => Self::SubF(SubFOp(op)),
            48 => Self::SubI(SubIOp(op)),
            49 => Self::SubUIExtended(SubUIExtendedOp(op)),
            50 => Self::TruncF(TruncFOp(op)),
            51 => Self::TruncI(TruncIOp(op)),
            52 => Self::UIToFP(UIToFPOp(op)),
            53 => Self::XOrI(XOrIOp(op)),
            _ => return None,
        })
    }
}

/// `arith.addf`: floating point addition operation.
#[derive(Clone, Copy)]
pub struct AddFOp<'a>(pub OpRef<'a>);

impl<'a> AddFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::AddF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.addf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.addi`: integer addition operation.
#[derive(Clone, Copy)]
pub struct AddIOp<'a>(pub OpRef<'a>);

impl<'a> AddIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::AddI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `overflowFlags`: Integer overflow arith flags.
    pub fn overflow_flags(self, cx: &Context) -> IntegerOverflowFlags { IntegerOverflowFlags(self.0.case(cx, "overflowFlags").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.addi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.addui_extended`: extended unsigned integer addition operation returning sum and overflow bit.
#[derive(Clone, Copy)]
pub struct AddUIExtendedOp<'a>(pub OpRef<'a>);

impl<'a> AddUIExtendedOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::AddUIExtended(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `sum`: signless-non-zero-bitwidth-integer-like.
    pub fn sum(self) -> ValueId { self.0.result(0) }
    /// `overflow`: bool-like.
    pub fn overflow(self) -> ValueId { self.0.result(1) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, sum: Type, overflow: Type) -> OpState { OpState::new(cx.name("arith.addui_extended"), loc).operands(&[lhs]).operands(&[rhs]).results(&[sum]).results(&[overflow]).with_defaults(cx) }
}

/// `arith.andi`: integer binary and.
#[derive(Clone, Copy)]
pub struct AndIOp<'a>(pub OpRef<'a>);

impl<'a> AndIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::AndI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.andi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.bitcast`: bitcast between values of equal bit width.
#[derive(Clone, Copy)]
pub struct BitcastOp<'a>(pub OpRef<'a>);

impl<'a> BitcastOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::Bitcast(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: non-zero-bitwidth-signless-integer-or-float-like or memref of non-zero-bitwidth signless integer or float.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: non-zero-bitwidth-signless-integer-or-float-like or memref of non-zero-bitwidth signless integer or float.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.bitcast"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.ceildivsi`: signed ceil integer division operation.
#[derive(Clone, Copy)]
pub struct CeilDivSIOp<'a>(pub OpRef<'a>);

impl<'a> CeilDivSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::CeilDivSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.ceildivsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.ceildivui`: unsigned ceil integer division operation.
#[derive(Clone, Copy)]
pub struct CeilDivUIOp<'a>(pub OpRef<'a>);

impl<'a> CeilDivUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::CeilDivUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.ceildivui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.cmpf`: floating-point comparison operation.
#[derive(Clone, Copy)]
pub struct CmpFOp<'a>(pub OpRef<'a>);

impl<'a> CmpFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::CmpF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: bool-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `predicate`: allowed 64-bit signless integer cases: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15.
    pub fn predicate(self, cx: &Context) -> Option<CmpFPredicate> { self.0.case(cx, "predicate").and_then(CmpFPredicate::from_number) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type, predicate: Attr) -> OpState { OpState::new(cx.name("arith.cmpf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).set(cx, "predicate", predicate).with_defaults(cx) }
}

/// `arith.cmpi`: integer comparison operation.
#[derive(Clone, Copy)]
pub struct CmpIOp<'a>(pub OpRef<'a>);

impl<'a> CmpIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::CmpI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: bool-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `predicate`: allowed 64-bit signless integer cases: 0, 1, 2, 3, 4, 5, 6, 7, 8, 9.
    pub fn predicate(self, cx: &Context) -> Option<CmpIPredicate> { self.0.case(cx, "predicate").and_then(CmpIPredicate::from_number) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type, predicate: Attr) -> OpState { OpState::new(cx.name("arith.cmpi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).set(cx, "predicate", predicate).with_defaults(cx) }
}

/// `arith.constant`: integer or floating point constant.
#[derive(Clone, Copy)]
pub struct ConstantOp<'a>(pub OpRef<'a>);

impl<'a> ConstantOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::Constant(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `result`: any non-token type.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `value`: TypedAttr instance.
    pub fn value(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "value") }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, result: Type, value: Attr) -> OpState { OpState::new(cx.name("arith.constant"), loc).results(&[result]).set(cx, "value", value).with_defaults(cx) }
}

/// `arith.convertf`: cast between floating-point types of the same bitwidth.
#[derive(Clone, Copy)]
pub struct ConvertFOp<'a>(pub OpRef<'a>);

impl<'a> ConvertFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ConvertF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.convertf"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.divf`: floating point division operation.
#[derive(Clone, Copy)]
pub struct DivFOp<'a>(pub OpRef<'a>);

impl<'a> DivFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::DivF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.divf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.divsi`: signed integer division operation.
#[derive(Clone, Copy)]
pub struct DivSIOp<'a>(pub OpRef<'a>);

impl<'a> DivSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::DivSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `isExact`: unit attribute.
    pub fn is_exact(self, cx: &Context) -> bool { self.0.attr(cx, "isExact").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.divsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.divui`: unsigned integer division operation.
#[derive(Clone, Copy)]
pub struct DivUIOp<'a>(pub OpRef<'a>);

impl<'a> DivUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::DivUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `isExact`: unit attribute.
    pub fn is_exact(self, cx: &Context) -> bool { self.0.attr(cx, "isExact").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.divui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.extf`: cast from floating-point to wider floating-point.
#[derive(Clone, Copy)]
pub struct ExtFOp<'a>(pub OpRef<'a>);

impl<'a> ExtFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ExtF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.extf"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.extsi`: integer sign extension operation.
#[derive(Clone, Copy)]
pub struct ExtSIOp<'a>(pub OpRef<'a>);

impl<'a> ExtSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ExtSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-fixed-width-integer-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-fixed-width-integer-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.extsi"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.extui`: integer zero extension operation.
#[derive(Clone, Copy)]
pub struct ExtUIOp<'a>(pub OpRef<'a>);

impl<'a> ExtUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ExtUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-fixed-width-integer-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-fixed-width-integer-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `nonNeg`: unit attribute.
    pub fn non_neg(self, cx: &Context) -> bool { self.0.attr(cx, "nonNeg").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.extui"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.floordivsi`: signed floor integer division operation.
#[derive(Clone, Copy)]
pub struct FloorDivSIOp<'a>(pub OpRef<'a>);

impl<'a> FloorDivSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::FloorDivSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.floordivsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.flush_denormals`: flush denormal floating-point values to zero.
#[derive(Clone, Copy)]
pub struct FlushDenormalsOp<'a>(pub OpRef<'a>);

impl<'a> FlushDenormalsOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::FlushDenormals(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `operand`: floating-point-like.
    pub fn operand(self) -> ValueId { self.0.operand(0) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, operand: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.flush_denormals"), loc).operands(&[operand]).results(&[result]).with_defaults(cx) }
}

/// `arith.fptosi`: cast from floating-point type to integer type.
#[derive(Clone, Copy)]
pub struct FPToSIOp<'a>(pub OpRef<'a>);

impl<'a> FPToSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::FPToSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-fixed-width-integer-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.fptosi"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.fptoui`: cast from floating-point type to integer type.
#[derive(Clone, Copy)]
pub struct FPToUIOp<'a>(pub OpRef<'a>);

impl<'a> FPToUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::FPToUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-fixed-width-integer-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.fptoui"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.index_cast`: cast between index and integer types.
#[derive(Clone, Copy)]
pub struct IndexCastOp<'a>(pub OpRef<'a>);

impl<'a> IndexCastOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::IndexCast(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-non-zero-bitwidth-integer-like or memref of signless-integer.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-non-zero-bitwidth-integer-like or memref of signless-integer.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.index_cast"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.index_castui`: unsigned cast between index and integer types.
#[derive(Clone, Copy)]
pub struct IndexCastUIOp<'a>(pub OpRef<'a>);

impl<'a> IndexCastUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::IndexCastUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-non-zero-bitwidth-integer-like or memref of signless-integer.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-non-zero-bitwidth-integer-like or memref of signless-integer.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `nonNeg`: unit attribute.
    pub fn non_neg(self, cx: &Context) -> bool { self.0.attr(cx, "nonNeg").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.index_castui"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.maximumf`: floating-point maximum operation.
#[derive(Clone, Copy)]
pub struct MaximumFOp<'a>(pub OpRef<'a>);

impl<'a> MaximumFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MaximumF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.maximumf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.maxnumf`: floating-point maximum operation.
#[derive(Clone, Copy)]
pub struct MaxNumFOp<'a>(pub OpRef<'a>);

impl<'a> MaxNumFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MaxNumF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.maxnumf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.maxsi`: signed integer maximum operation.
#[derive(Clone, Copy)]
pub struct MaxSIOp<'a>(pub OpRef<'a>);

impl<'a> MaxSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MaxSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.maxsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.maxui`: unsigned integer maximum operation.
#[derive(Clone, Copy)]
pub struct MaxUIOp<'a>(pub OpRef<'a>);

impl<'a> MaxUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MaxUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.maxui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.minimumf`: floating-point minimum operation.
#[derive(Clone, Copy)]
pub struct MinimumFOp<'a>(pub OpRef<'a>);

impl<'a> MinimumFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MinimumF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.minimumf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.minnumf`: floating-point minimum operation.
#[derive(Clone, Copy)]
pub struct MinNumFOp<'a>(pub OpRef<'a>);

impl<'a> MinNumFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MinNumF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.minnumf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.minsi`: signed integer minimum operation.
#[derive(Clone, Copy)]
pub struct MinSIOp<'a>(pub OpRef<'a>);

impl<'a> MinSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MinSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.minsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.minui`: unsigned integer minimum operation.
#[derive(Clone, Copy)]
pub struct MinUIOp<'a>(pub OpRef<'a>);

impl<'a> MinUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MinUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.minui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.mulf`: floating point multiplication operation.
#[derive(Clone, Copy)]
pub struct MulFOp<'a>(pub OpRef<'a>);

impl<'a> MulFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MulF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.mulf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.muli`: Integer multiplication operation.
#[derive(Clone, Copy)]
pub struct MulIOp<'a>(pub OpRef<'a>);

impl<'a> MulIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MulI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `overflowFlags`: Integer overflow arith flags.
    pub fn overflow_flags(self, cx: &Context) -> IntegerOverflowFlags { IntegerOverflowFlags(self.0.case(cx, "overflowFlags").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.muli"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.mulsi_extended`: extended signed integer multiplication operation.
#[derive(Clone, Copy)]
pub struct MulSIExtendedOp<'a>(pub OpRef<'a>);

impl<'a> MulSIExtendedOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MulSIExtended(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `low`: signless-non-zero-bitwidth-integer-like.
    pub fn low(self) -> ValueId { self.0.result(0) }
    /// `high`: signless-non-zero-bitwidth-integer-like.
    pub fn high(self) -> ValueId { self.0.result(1) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, low: Type, high: Type) -> OpState { OpState::new(cx.name("arith.mulsi_extended"), loc).operands(&[lhs]).operands(&[rhs]).results(&[low]).results(&[high]).with_defaults(cx) }
}

/// `arith.mului_extended`: extended unsigned integer multiplication operation.
#[derive(Clone, Copy)]
pub struct MulUIExtendedOp<'a>(pub OpRef<'a>);

impl<'a> MulUIExtendedOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::MulUIExtended(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `low`: signless-non-zero-bitwidth-integer-like.
    pub fn low(self) -> ValueId { self.0.result(0) }
    /// `high`: signless-non-zero-bitwidth-integer-like.
    pub fn high(self) -> ValueId { self.0.result(1) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, low: Type, high: Type) -> OpState { OpState::new(cx.name("arith.mului_extended"), loc).operands(&[lhs]).operands(&[rhs]).results(&[low]).results(&[high]).with_defaults(cx) }
}

/// `arith.negf`: floating point negation.
#[derive(Clone, Copy)]
pub struct NegFOp<'a>(pub OpRef<'a>);

impl<'a> NegFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::NegF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `operand`: floating-point-like.
    pub fn operand(self) -> ValueId { self.0.operand(0) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, operand: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.negf"), loc).operands(&[operand]).results(&[result]).with_defaults(cx) }
}

/// `arith.ori`: integer binary or.
#[derive(Clone, Copy)]
pub struct OrIOp<'a>(pub OpRef<'a>);

impl<'a> OrIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::OrI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.ori"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.remf`: floating point division remainder operation.
#[derive(Clone, Copy)]
pub struct RemFOp<'a>(pub OpRef<'a>);

impl<'a> RemFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::RemF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.remf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.remsi`: signed integer division remainder operation.
#[derive(Clone, Copy)]
pub struct RemSIOp<'a>(pub OpRef<'a>);

impl<'a> RemSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::RemSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.remsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.remui`: unsigned integer division remainder operation.
#[derive(Clone, Copy)]
pub struct RemUIOp<'a>(pub OpRef<'a>);

impl<'a> RemUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::RemUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.remui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.scaling_extf`: Upcasts input floats using provided scales values following OCP MXFP Spec.
#[derive(Clone, Copy)]
pub struct ScalingExtFOp<'a>(pub OpRef<'a>);

impl<'a> ScalingExtFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ScalingExtF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `scale`: floating-point-like.
    pub fn scale(self) -> ValueId { self.0.operand(1) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, scale: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.scaling_extf"), loc).operands(&[in_]).operands(&[scale]).results(&[out]).with_defaults(cx) }
}

/// `arith.scaling_truncf`: Downcasts input floating point values using provided scales values following OCP MXFP Spec.
#[derive(Clone, Copy)]
pub struct ScalingTruncFOp<'a>(pub OpRef<'a>);

impl<'a> ScalingTruncFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ScalingTruncF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `scale`: floating-point-like.
    pub fn scale(self) -> ValueId { self.0.operand(1) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, scale: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.scaling_truncf"), loc).operands(&[in_]).operands(&[scale]).results(&[out]).with_defaults(cx) }
}

/// `arith.select`: select operation.
#[derive(Clone, Copy)]
pub struct SelectOp<'a>(pub OpRef<'a>);

impl<'a> SelectOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::Select(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `condition`: bool-like.
    pub fn condition(self) -> ValueId { self.0.operand(0) }
    /// `true_value`: any non-token type.
    pub fn true_value(self) -> ValueId { self.0.operand(1) }
    /// `false_value`: any non-token type.
    pub fn false_value(self) -> ValueId { self.0.operand(2) }
    /// `result`: any non-token type.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, condition: ValueId, true_value: ValueId, false_value: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.select"), loc).operands(&[condition]).operands(&[true_value]).operands(&[false_value]).results(&[result]).with_defaults(cx) }
}

/// `arith.shli`: integer left-shift.
#[derive(Clone, Copy)]
pub struct ShLIOp<'a>(pub OpRef<'a>);

impl<'a> ShLIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ShLI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `overflowFlags`: Integer overflow arith flags.
    pub fn overflow_flags(self, cx: &Context) -> IntegerOverflowFlags { IntegerOverflowFlags(self.0.case(cx, "overflowFlags").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.shli"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.shrsi`: signed integer right-shift.
#[derive(Clone, Copy)]
pub struct ShRSIOp<'a>(pub OpRef<'a>);

impl<'a> ShRSIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ShRSI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `isExact`: unit attribute.
    pub fn is_exact(self, cx: &Context) -> bool { self.0.attr(cx, "isExact").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.shrsi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.shrui`: unsigned integer right-shift.
#[derive(Clone, Copy)]
pub struct ShRUIOp<'a>(pub OpRef<'a>);

impl<'a> ShRUIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::ShRUI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `isExact`: unit attribute.
    pub fn is_exact(self, cx: &Context) -> bool { self.0.attr(cx, "isExact").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.shrui"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.sitofp`: cast from integer type to floating-point.
#[derive(Clone, Copy)]
pub struct SIToFPOp<'a>(pub OpRef<'a>);

impl<'a> SIToFPOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::SIToFP(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-fixed-width-integer-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.sitofp"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.subf`: floating point subtraction operation.
#[derive(Clone, Copy)]
pub struct SubFOp<'a>(pub OpRef<'a>);

impl<'a> SubFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::SubF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: floating-point-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: floating-point-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: floating-point-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.subf"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.subi`: Integer subtraction operation.
#[derive(Clone, Copy)]
pub struct SubIOp<'a>(pub OpRef<'a>);

impl<'a> SubIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::SubI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `overflowFlags`: Integer overflow arith flags.
    pub fn overflow_flags(self, cx: &Context) -> IntegerOverflowFlags { IntegerOverflowFlags(self.0.case(cx, "overflowFlags").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.subi"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// `arith.subui_extended`: extended unsigned integer subtraction operation returning difference and borrow bit.
#[derive(Clone, Copy)]
pub struct SubUIExtendedOp<'a>(pub OpRef<'a>);

impl<'a> SubUIExtendedOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::SubUIExtended(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `diff`: signless-non-zero-bitwidth-integer-like.
    pub fn diff(self) -> ValueId { self.0.result(0) }
    /// `borrow`: bool-like.
    pub fn borrow(self) -> ValueId { self.0.result(1) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, diff: Type, borrow: Type) -> OpState { OpState::new(cx.name("arith.subui_extended"), loc).operands(&[lhs]).operands(&[rhs]).results(&[diff]).results(&[borrow]).with_defaults(cx) }
}

/// `arith.truncf`: cast from floating-point to narrower floating-point.
#[derive(Clone, Copy)]
pub struct TruncFOp<'a>(pub OpRef<'a>);

impl<'a> TruncFOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::TruncF(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: floating-point-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `roundingmode`: Floating point rounding mode.
    pub fn roundingmode(self, cx: &Context) -> Option<RoundingMode> { self.0.case(cx, "roundingmode").and_then(RoundingMode::from_number) }
    /// `fastmath`: Floating point fast math flags.
    pub fn fastmath(self, cx: &Context) -> FastMathFlags { FastMathFlags(self.0.case(cx, "fastmath").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.truncf"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.trunci`: integer truncation operation.
#[derive(Clone, Copy)]
pub struct TruncIOp<'a>(pub OpRef<'a>);

impl<'a> TruncIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::TruncI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-fixed-width-integer-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: signless-fixed-width-integer-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `overflowFlags`: Integer overflow arith flags.
    pub fn overflow_flags(self, cx: &Context) -> IntegerOverflowFlags { IntegerOverflowFlags(self.0.case(cx, "overflowFlags").unwrap_or(0)) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.trunci"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.uitofp`: cast from unsigned integer type to floating-point.
#[derive(Clone, Copy)]
pub struct UIToFPOp<'a>(pub OpRef<'a>);

impl<'a> UIToFPOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::UIToFP(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `in`: signless-fixed-width-integer-like.
    pub fn in_(self) -> ValueId { self.0.operand(0) }
    /// `out`: floating-point-like.
    pub fn out(self) -> ValueId { self.0.result(0) }
    /// `nonNeg`: unit attribute.
    pub fn non_neg(self, cx: &Context) -> bool { self.0.attr(cx, "nonNeg").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, in_: ValueId, out: Type) -> OpState { OpState::new(cx.name("arith.uitofp"), loc).operands(&[in_]).results(&[out]).with_defaults(cx) }
}

/// `arith.xori`: integer binary xor.
#[derive(Clone, Copy)]
pub struct XOrIOp<'a>(pub OpRef<'a>);

impl<'a> XOrIOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Arith::XOrI(op)) = Arith::view(cx, op) { Some(op) } else { None }
    }
    /// `lhs`: signless-non-zero-bitwidth-integer-like.
    pub fn lhs(self) -> ValueId { self.0.operand(0) }
    /// `rhs`: signless-non-zero-bitwidth-integer-like.
    pub fn rhs(self) -> ValueId { self.0.operand(1) }
    /// `result`: signless-non-zero-bitwidth-integer-like.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lhs: ValueId, rhs: ValueId, result: Type) -> OpState { OpState::new(cx.name("arith.xori"), loc).operands(&[lhs]).operands(&[rhs]).results(&[result]).with_defaults(cx) }
}

/// One of the numbers of `CmpFPredicate`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CmpFPredicate {
    /// `false`
    False = 0,
    /// `oeq`
    Oeq = 1,
    /// `ogt`
    Ogt = 2,
    /// `oge`
    Oge = 3,
    /// `olt`
    Olt = 4,
    /// `ole`
    Ole = 5,
    /// `one`
    One = 6,
    /// `ord`
    Ord = 7,
    /// `ueq`
    Ueq = 8,
    /// `ugt`
    Ugt = 9,
    /// `uge`
    Uge = 10,
    /// `ult`
    Ult = 11,
    /// `ule`
    Ule = 12,
    /// `une`
    Une = 13,
    /// `uno`
    Uno = 14,
    /// `true`
    True = 15,
}

impl CmpFPredicate {
    /// The case with this number.
    pub fn from_number(number: i64) -> Option<Self> {
        Some(match number {
            0 => Self::False,
            1 => Self::Oeq,
            2 => Self::Ogt,
            3 => Self::Oge,
            4 => Self::Olt,
            5 => Self::Ole,
            6 => Self::One,
            7 => Self::Ord,
            8 => Self::Ueq,
            9 => Self::Ugt,
            10 => Self::Uge,
            11 => Self::Ult,
            12 => Self::Ule,
            13 => Self::Une,
            14 => Self::Uno,
            15 => Self::True,
            _ => return None,
        })
    }
}

impl CmpFPredicate {
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr { cx.int(cx.int_type(64), self as i64) }
}

/// One of the numbers of `CmpIPredicate`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CmpIPredicate {
    /// `eq`
    Eq = 0,
    /// `ne`
    Ne = 1,
    /// `slt`
    Slt = 2,
    /// `sle`
    Sle = 3,
    /// `sgt`
    Sgt = 4,
    /// `sge`
    Sge = 5,
    /// `ult`
    Ult = 6,
    /// `ule`
    Ule = 7,
    /// `ugt`
    Ugt = 8,
    /// `uge`
    Uge = 9,
}

impl CmpIPredicate {
    /// The case with this number.
    pub fn from_number(number: i64) -> Option<Self> {
        Some(match number {
            0 => Self::Eq,
            1 => Self::Ne,
            2 => Self::Slt,
            3 => Self::Sle,
            4 => Self::Sgt,
            5 => Self::Sge,
            6 => Self::Ult,
            7 => Self::Ule,
            8 => Self::Ugt,
            9 => Self::Uge,
            _ => return None,
        })
    }
}

impl CmpIPredicate {
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr { cx.int(cx.int_type(64), self as i64) }
}

/// Any of the bits of `FastMathFlags`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FastMathFlags(pub i64);

impl FastMathFlags {
    /// `none`
    pub const NONE: Self = Self(0);
    /// `reassoc`
    pub const REASSOC: Self = Self(1);
    /// `nnan`
    pub const NNAN: Self = Self(2);
    /// `ninf`
    pub const NINF: Self = Self(4);
    /// `nsz`
    pub const NSZ: Self = Self(8);
    /// `arcp`
    pub const ARCP: Self = Self(16);
    /// `contract`
    pub const CONTRACT: Self = Self(32);
    /// `afn`
    pub const AFN: Self = Self(64);
    /// `fast`
    pub const FAST: Self = Self(127);
    /// Whether all bits of another are in this one.
    pub fn has(self, other: Self) -> bool { self.0 & other.0 == other.0 }
}

impl FastMathFlags {
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr { cx.case_attr("arith", "fastmath", self.0) }
}

/// Any of the bits of `IntegerOverflowFlags`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct IntegerOverflowFlags(pub i64);

impl IntegerOverflowFlags {
    /// `none`
    pub const NONE: Self = Self(0);
    /// `nsw`
    pub const NSW: Self = Self(1);
    /// `nuw`
    pub const NUW: Self = Self(2);
    /// Whether all bits of another are in this one.
    pub fn has(self, other: Self) -> bool { self.0 & other.0 == other.0 }
}

impl IntegerOverflowFlags {
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr { cx.case_attr("arith", "overflow", self.0) }
}

/// One of the numbers of `RoundingMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoundingMode {
    /// `to_nearest_even`
    ToNearestEven = 0,
    /// `downward`
    Downward = 1,
    /// `upward`
    Upward = 2,
    /// `toward_zero`
    TowardZero = 3,
    /// `to_nearest_away`
    ToNearestAway = 4,
}

impl RoundingMode {
    /// The case with this number.
    pub fn from_number(number: i64) -> Option<Self> {
        Some(match number {
            0 => Self::ToNearestEven,
            1 => Self::Downward,
            2 => Self::Upward,
            3 => Self::TowardZero,
            4 => Self::ToNearestAway,
            _ => return None,
        })
    }
}

impl RoundingMode {
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr { cx.int(cx.int_type(32), self as i64) }
}
