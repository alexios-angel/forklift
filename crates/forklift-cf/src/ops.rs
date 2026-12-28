//! The operations of the `cf` dialect. forklift-declare wrote this from cf.toml, so don't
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
    let mut dialect = load(include_str!("cf.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<Cf<'static>>());
    dialect
}

/// An operation of the `cf` dialect.
#[derive(Clone, Copy)]
pub enum Cf<'a> {
    /// `cf.assert`: Assert operation with message attribute.
    Assert(AssertOp<'a>),
    /// `cf.br`: Branch operation.
    Branch(BranchOp<'a>),
    /// `cf.cond_br`: Conditional branch operation.
    CondBranch(CondBranchOp<'a>),
    /// `cf.switch`: Switch operation.
    Switch(SwitchOp<'a>),
}

impl<'a> Cf<'a> {
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        Some(match cx.place_in(TypeId::of::<Cf<'static>>(), op.name())? {
            0 => Self::Assert(AssertOp(op)),
            1 => Self::Branch(BranchOp(op)),
            2 => Self::CondBranch(CondBranchOp(op)),
            3 => Self::Switch(SwitchOp(op)),
            _ => return None,
        })
    }
}

/// `cf.assert`: Assert operation with message attribute.
#[derive(Clone, Copy)]
pub struct AssertOp<'a>(pub OpRef<'a>);

impl<'a> AssertOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Cf::Assert(op)) = Cf::view(cx, op) { Some(op) } else { None }
    }
    /// `arg`: 1-bit signless integer.
    pub fn arg(self) -> ValueId { self.0.operand(0) }
    /// `msg`: string attribute.
    pub fn msg(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "msg") }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, arg: ValueId, msg: Attr) -> OpState { OpState::new(cx.name("cf.assert"), loc).operands(&[arg]).set(cx, "msg", msg).with_defaults(cx) }
}

/// `cf.br`: Branch operation.
#[derive(Clone, Copy)]
pub struct BranchOp<'a>(pub OpRef<'a>);

impl<'a> BranchOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Cf::Branch(op)) = Cf::view(cx, op) { Some(op) } else { None }
    }
    /// `destOperands`: any non-token type.
    pub fn dest_operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// `dest`.
    pub fn dest(self) -> BlockId { self.0.successors()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, dest_operands: &[ValueId], dest: BlockId) -> OpState { OpState::new(cx.name("cf.br"), loc).operands(dest_operands).successors(&[dest]).with_defaults(cx) }
}

/// `cf.cond_br`: Conditional branch operation.
#[derive(Clone, Copy)]
pub struct CondBranchOp<'a>(pub OpRef<'a>);

impl<'a> CondBranchOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Cf::CondBranch(op)) = Cf::view(cx, op) { Some(op) } else { None }
    }
    /// `condition`: 1-bit signless integer.
    pub fn condition(self) -> ValueId { self.0.operand(0) }
    /// `trueDestOperands`: any non-token type.
    pub fn true_dest_operands(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "trueDestOperands")) }
    /// `falseDestOperands`: any non-token type.
    pub fn false_dest_operands(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "falseDestOperands")) }
    /// `branch_weights`: i32 dense array attribute.
    pub fn branch_weights(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "branch_weights") }
    /// `trueDest`.
    pub fn true_dest(self) -> BlockId { self.0.successors()[0] }
    /// `falseDest`.
    pub fn false_dest(self) -> BlockId { self.0.successors()[1] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, condition: ValueId, true_dest_operands: &[ValueId], false_dest_operands: &[ValueId], true_dest: BlockId, false_dest: BlockId) -> OpState { OpState::new(cx.name("cf.cond_br"), loc).operands(&[condition]).operands(true_dest_operands).operands(false_dest_operands).sizes(cx, "operandSegmentSizes", &[1, true_dest_operands.len(), false_dest_operands.len()]).successors(&[true_dest]).successors(&[false_dest]).with_defaults(cx) }
}

/// `cf.switch`: Switch operation.
#[derive(Clone, Copy)]
pub struct SwitchOp<'a>(pub OpRef<'a>);

impl<'a> SwitchOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Cf::Switch(op)) = Cf::view(cx, op) { Some(op) } else { None }
    }
    /// `flag`: integer.
    pub fn flag(self) -> ValueId { self.0.operand(0) }
    /// `defaultOperands`: any non-token type.
    pub fn default_operands(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "defaultOperands")) }
    /// `caseOperands`: any non-token type.
    pub fn case_operands(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "caseOperands")) }
    /// `case_values`: integer elements attribute.
    pub fn case_values(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "case_values") }
    /// `case_operand_segments`: i32 dense array attribute.
    pub fn case_operand_segments(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "case_operand_segments") }
    /// `defaultDestination`.
    pub fn default_destination(self) -> BlockId { self.0.successors()[0] }
    /// `caseDestinations`.
    pub fn case_destinations(self) -> &'a [BlockId] { &self.0.successors()[1..] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, flag: ValueId, default_operands: &[ValueId], case_operands: &[ValueId], case_operand_segments: Attr, default_destination: BlockId, case_destinations: &[BlockId]) -> OpState { OpState::new(cx.name("cf.switch"), loc).operands(&[flag]).operands(default_operands).operands(case_operands).sizes(cx, "operandSegmentSizes", &[1, default_operands.len(), case_operands.len()]).set(cx, "case_operand_segments", case_operand_segments).successors(&[default_destination]).successors(case_destinations).with_defaults(cx) }
}
