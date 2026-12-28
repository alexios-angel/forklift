//! The operations of the `func` dialect. forklift-declare wrote this from func.toml, so don't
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
    let mut dialect = load(include_str!("func.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<Func<'static>>());
    dialect
}

/// An operation of the `func` dialect.
#[derive(Clone, Copy)]
pub enum Func<'a> {
    /// `func.call`: call operation.
    Call(CallOp<'a>),
    /// `func.call_indirect`: indirect call operation.
    CallIndirect(CallIndirectOp<'a>),
    /// `func.constant`: constant.
    Constant(ConstantOp<'a>),
    /// `func.func`: An operation with a name containing a single `SSACFG` region.
    Func(FuncOp<'a>),
    /// `func.return`: Function return operation.
    Return(ReturnOp<'a>),
}

impl<'a> Func<'a> {
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        Some(match cx.place_in(TypeId::of::<Func<'static>>(), op.name())? {
            0 => Self::Call(CallOp(op)),
            1 => Self::CallIndirect(CallIndirectOp(op)),
            2 => Self::Constant(ConstantOp(op)),
            3 => Self::Func(FuncOp(op)),
            4 => Self::Return(ReturnOp(op)),
            _ => return None,
        })
    }
}

/// `func.call`: call operation.
#[derive(Clone, Copy)]
pub struct CallOp<'a>(pub OpRef<'a>);

impl<'a> CallOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Func::Call(op)) = Func::view(cx, op) { Some(op) } else { None }
    }
    /// `operands`: any non-token type.
    pub fn operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// `callee`: flat symbol reference attribute.
    pub fn callee(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "callee") }
    /// `arg_attrs`: Array of dictionary attributes.
    pub fn arg_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "arg_attrs") }
    /// `res_attrs`: Array of dictionary attributes.
    pub fn res_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "res_attrs") }
    /// `no_inline`: unit attribute.
    pub fn no_inline(self, cx: &Context) -> bool { self.0.attr(cx, "no_inline").is_some() }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, operands: &[ValueId], unnamed_0: &[Type], callee: Attr) -> OpState { OpState::new(cx.name("func.call"), loc).operands(operands).results(unnamed_0).set(cx, "callee", callee).with_defaults(cx) }
}

/// `func.call_indirect`: indirect call operation.
#[derive(Clone, Copy)]
pub struct CallIndirectOp<'a>(pub OpRef<'a>);

impl<'a> CallIndirectOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Func::CallIndirect(op)) = Func::view(cx, op) { Some(op) } else { None }
    }
    /// `callee`: function type.
    pub fn callee(self) -> ValueId { self.0.operand(0) }
    /// `callee_operands`: any non-token type.
    pub fn callee_operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(1..self.0.operands().len()) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `arg_attrs`: Array of dictionary attributes.
    pub fn arg_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "arg_attrs") }
    /// `res_attrs`: Array of dictionary attributes.
    pub fn res_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "res_attrs") }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, callee: ValueId, callee_operands: &[ValueId], results: &[Type]) -> OpState { OpState::new(cx.name("func.call_indirect"), loc).operands(&[callee]).operands(callee_operands).results(results).with_defaults(cx) }
}

/// `func.constant`: constant.
#[derive(Clone, Copy)]
pub struct ConstantOp<'a>(pub OpRef<'a>);

impl<'a> ConstantOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Func::Constant(op)) = Func::view(cx, op) { Some(op) } else { None }
    }
    /// `value`: flat symbol reference attribute.
    pub fn value(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "value") }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, unnamed_0: Type, value: Attr) -> OpState { OpState::new(cx.name("func.constant"), loc).results(&[unnamed_0]).set(cx, "value", value).with_defaults(cx) }
}

/// `func.func`: An operation with a name containing a single `SSACFG` region.
#[derive(Clone, Copy)]
pub struct FuncOp<'a>(pub OpRef<'a>);

impl<'a> FuncOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Func::Func(op)) = Func::view(cx, op) { Some(op) } else { None }
    }
    /// `sym_name`: string attribute.
    pub fn sym_name(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "sym_name") }
    /// `function_type`: type attribute of function type.
    pub fn function_type(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "function_type") }
    /// `sym_visibility`: string attribute.
    pub fn sym_visibility(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "sym_visibility") }
    /// `arg_attrs`: Array of dictionary attributes.
    pub fn arg_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "arg_attrs") }
    /// `res_attrs`: Array of dictionary attributes.
    pub fn res_attrs(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "res_attrs") }
    /// `no_inline`: unit attribute.
    pub fn no_inline(self, cx: &Context) -> bool { self.0.attr(cx, "no_inline").is_some() }
    /// `body`.
    pub fn body(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, sym_name: Attr, function_type: Attr, body: RegionId) -> OpState { OpState::new(cx.name("func.func"), loc).set(cx, "sym_name", sym_name).set(cx, "function_type", function_type).regions(&[body]).with_defaults(cx) }
}

/// `func.return`: Function return operation.
#[derive(Clone, Copy)]
pub struct ReturnOp<'a>(pub OpRef<'a>);

impl<'a> ReturnOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Func::Return(op)) = Func::view(cx, op) { Some(op) } else { None }
    }
    /// `operands`: any non-token type.
    pub fn operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, operands: &[ValueId]) -> OpState { OpState::new(cx.name("func.return"), loc).operands(operands).with_defaults(cx) }
}
