//! The operations of the `ub` dialect. forklift-declare wrote this from ub.toml, so don't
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
    let mut dialect = load(include_str!("ub.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<Ub<'static>>());
    dialect
}

/// An operation of the `ub` dialect.
#[derive(Clone, Copy)]
pub enum Ub<'a> {
    /// `ub.poison`: Poisoned constant operation.
    Poison(PoisonOp<'a>),
    /// `ub.unreachable`: Unreachable operation.
    Unreachable(UnreachableOp<'a>),
}

impl<'a> Ub<'a> {
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        Some(match cx.place_in(TypeId::of::<Ub<'static>>(), op.name())? {
            0 => Self::Poison(PoisonOp(op)),
            1 => Self::Unreachable(UnreachableOp(op)),
            _ => return None,
        })
    }
}

/// `ub.poison`: Poisoned constant operation.
#[derive(Clone, Copy)]
pub struct PoisonOp<'a>(pub OpRef<'a>);

impl<'a> PoisonOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Ub::Poison(op)) = Ub::view(cx, op) { Some(op) } else { None }
    }
    /// `result`: any non-token type.
    pub fn result(self) -> ValueId { self.0.result(0) }
    /// `value`: PoisonAttrInterface instance.
    pub fn value(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "value") }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, result: Type) -> OpState { OpState::new(cx.name("ub.poison"), loc).results(&[result]).with_defaults(cx) }
}

/// `ub.unreachable`: Unreachable operation.
#[derive(Clone, Copy)]
pub struct UnreachableOp<'a>(pub OpRef<'a>);

impl<'a> UnreachableOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Ub::Unreachable(op)) = Ub::view(cx, op) { Some(op) } else { None }
    }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc) -> OpState { OpState::new(cx.name("ub.unreachable"), loc).with_defaults(cx) }
}
