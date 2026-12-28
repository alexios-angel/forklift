//! The operations of the `scf` dialect. forklift-declare wrote this from scf.toml, so don't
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
    let mut dialect = load(include_str!("scf.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<Scf<'static>>());
    dialect
}

/// An operation of the `scf` dialect.
#[derive(Clone, Copy)]
pub enum Scf<'a> {
    /// `scf.condition`: loop continuation condition.
    Condition(ConditionOp<'a>),
    /// `scf.execute_region`: operation that executes its region exactly once.
    ExecuteRegion(ExecuteRegionOp<'a>),
    /// `scf.for`: for operation.
    For(ForOp<'a>),
    /// `scf.forall`: evaluate a block multiple times in parallel.
    Forall(ForallOp<'a>),
    /// `scf.forall.in_parallel`: terminates a `forall` block.
    InParallel(InParallelOp<'a>),
    /// `scf.if`: if-then-else operation.
    If(IfOp<'a>),
    /// `scf.index_switch`: switch-case operation on an index argument.
    IndexSwitch(IndexSwitchOp<'a>),
    /// `scf.parallel`: parallel for operation.
    Parallel(ParallelOp<'a>),
    /// `scf.reduce`: reduce operation for scf.parallel.
    Reduce(ReduceOp<'a>),
    /// `scf.reduce.return`: terminator for reduce operation.
    ReduceReturn(ReduceReturnOp<'a>),
    /// `scf.while`: a generic 'while' loop.
    While(WhileOp<'a>),
    /// `scf.yield`: loop yield and termination operation.
    Yield(YieldOp<'a>),
}

impl<'a> Scf<'a> {
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        Some(match cx.place_in(TypeId::of::<Scf<'static>>(), op.name())? {
            0 => Self::Condition(ConditionOp(op)),
            1 => Self::ExecuteRegion(ExecuteRegionOp(op)),
            2 => Self::For(ForOp(op)),
            3 => Self::Forall(ForallOp(op)),
            4 => Self::InParallel(InParallelOp(op)),
            5 => Self::If(IfOp(op)),
            6 => Self::IndexSwitch(IndexSwitchOp(op)),
            7 => Self::Parallel(ParallelOp(op)),
            8 => Self::Reduce(ReduceOp(op)),
            9 => Self::ReduceReturn(ReduceReturnOp(op)),
            10 => Self::While(WhileOp(op)),
            11 => Self::Yield(YieldOp(op)),
            _ => return None,
        })
    }
}

/// `scf.condition`: loop continuation condition.
#[derive(Clone, Copy)]
pub struct ConditionOp<'a>(pub OpRef<'a>);

impl<'a> ConditionOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::Condition(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `condition`: 1-bit signless integer.
    pub fn condition(self) -> ValueId { self.0.operand(0) }
    /// `args`: any non-token type.
    pub fn args(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(1..self.0.operands().len()) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, condition: ValueId, args: &[ValueId]) -> OpState { OpState::new(cx.name("scf.condition"), loc).operands(&[condition]).operands(args).with_defaults(cx) }
}

/// `scf.execute_region`: operation that executes its region exactly once.
#[derive(Clone, Copy)]
pub struct ExecuteRegionOp<'a>(pub OpRef<'a>);

impl<'a> ExecuteRegionOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::ExecuteRegion(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `no_inline`: unit attribute.
    pub fn no_inline(self, cx: &Context) -> bool { self.0.attr(cx, "no_inline").is_some() }
    /// `region`.
    pub fn region(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, unnamed_0: &[Type], region: RegionId) -> OpState { OpState::new(cx.name("scf.execute_region"), loc).results(unnamed_0).regions(&[region]).with_defaults(cx) }
}

/// `scf.for`: for operation.
#[derive(Clone, Copy)]
pub struct ForOp<'a>(pub OpRef<'a>);

impl<'a> ForOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::For(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `lowerBound`: signless integer or index.
    pub fn lower_bound(self) -> ValueId { self.0.operand(0) }
    /// `upperBound`: signless integer or index.
    pub fn upper_bound(self) -> ValueId { self.0.operand(1) }
    /// `step`: signless integer or index.
    pub fn step(self) -> ValueId { self.0.operand(2) }
    /// `initArgs`: any non-token type.
    pub fn init_args(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(3..self.0.operands().len()) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `unsignedCmp`: unit attribute.
    pub fn unsigned_cmp(self, cx: &Context) -> bool { self.0.attr(cx, "unsignedCmp").is_some() }
    /// `region`.
    pub fn region(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lower_bound: ValueId, upper_bound: ValueId, step: ValueId, init_args: &[ValueId], results: &[Type], region: RegionId) -> OpState { OpState::new(cx.name("scf.for"), loc).operands(&[lower_bound]).operands(&[upper_bound]).operands(&[step]).operands(init_args).results(results).regions(&[region]).with_defaults(cx) }
}

/// `scf.forall`: evaluate a block multiple times in parallel.
#[derive(Clone, Copy)]
pub struct ForallOp<'a>(pub OpRef<'a>);

impl<'a> ForallOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::Forall(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `dynamicLowerBound`: index.
    pub fn dynamic_lower_bound(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "dynamicLowerBound")) }
    /// `dynamicUpperBound`: index.
    pub fn dynamic_upper_bound(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "dynamicUpperBound")) }
    /// `dynamicStep`: index.
    pub fn dynamic_step(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "dynamicStep")) }
    /// `outputs`: ranked tensor of any non-token type values.
    pub fn outputs(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "outputs")) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `staticLowerBound`: i64 dense array attribute.
    pub fn static_lower_bound(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "staticLowerBound") }
    /// `staticUpperBound`: i64 dense array attribute.
    pub fn static_upper_bound(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "staticUpperBound") }
    /// `staticStep`: i64 dense array attribute.
    pub fn static_step(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "staticStep") }
    /// `mapping`: Device Mapping array attribute.
    pub fn mapping(self, cx: &Context) -> Option<Attr> { self.0.attr(cx, "mapping") }
    /// `region`.
    pub fn region(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, dynamic_lower_bound: &[ValueId], dynamic_upper_bound: &[ValueId], dynamic_step: &[ValueId], outputs: &[ValueId], results: &[Type], static_lower_bound: Attr, static_upper_bound: Attr, static_step: Attr, region: RegionId) -> OpState { OpState::new(cx.name("scf.forall"), loc).operands(dynamic_lower_bound).operands(dynamic_upper_bound).operands(dynamic_step).operands(outputs).sizes(cx, "operandSegmentSizes", &[dynamic_lower_bound.len(), dynamic_upper_bound.len(), dynamic_step.len(), outputs.len()]).results(results).set(cx, "staticLowerBound", static_lower_bound).set(cx, "staticUpperBound", static_upper_bound).set(cx, "staticStep", static_step).regions(&[region]).with_defaults(cx) }
}

/// `scf.forall.in_parallel`: terminates a `forall` block.
#[derive(Clone, Copy)]
pub struct InParallelOp<'a>(pub OpRef<'a>);

impl<'a> InParallelOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::InParallel(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `region`.
    pub fn region(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, region: RegionId) -> OpState { OpState::new(cx.name("scf.forall.in_parallel"), loc).regions(&[region]).with_defaults(cx) }
}

/// `scf.if`: if-then-else operation.
#[derive(Clone, Copy)]
pub struct IfOp<'a>(pub OpRef<'a>);

impl<'a> IfOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::If(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `condition`: 1-bit signless integer.
    pub fn condition(self) -> ValueId { self.0.operand(0) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `thenRegion`.
    pub fn then_region(self) -> RegionId { self.0.regions()[0] }
    /// `elseRegion`.
    pub fn else_region(self) -> RegionId { self.0.regions()[1] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, condition: ValueId, results: &[Type], then_region: RegionId, else_region: RegionId) -> OpState { OpState::new(cx.name("scf.if"), loc).operands(&[condition]).results(results).regions(&[then_region]).regions(&[else_region]).with_defaults(cx) }
}

/// `scf.index_switch`: switch-case operation on an index argument.
#[derive(Clone, Copy)]
pub struct IndexSwitchOp<'a>(pub OpRef<'a>);

impl<'a> IndexSwitchOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::IndexSwitch(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `arg`: index.
    pub fn arg(self) -> ValueId { self.0.operand(0) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `cases`: i64 dense array attribute.
    pub fn cases(self, cx: &Context) -> Vec<i64> { self.0.ints(cx, "cases") }
    /// `defaultRegion`.
    pub fn default_region(self) -> RegionId { self.0.regions()[0] }
    /// `caseRegions`.
    pub fn case_regions(self) -> &'a [RegionId] { &self.0.regions()[1..] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, arg: ValueId, results: &[Type], cases: Attr, default_region: RegionId, case_regions: &[RegionId]) -> OpState { OpState::new(cx.name("scf.index_switch"), loc).operands(&[arg]).results(results).set(cx, "cases", cases).regions(&[default_region]).regions(case_regions).with_defaults(cx) }
}

/// `scf.parallel`: parallel for operation.
#[derive(Clone, Copy)]
pub struct ParallelOp<'a>(pub OpRef<'a>);

impl<'a> ParallelOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::Parallel(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `lowerBound`: index.
    pub fn lower_bound(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "lowerBound")) }
    /// `upperBound`: index.
    pub fn upper_bound(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "upperBound")) }
    /// `step`: index.
    pub fn step(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "step")) }
    /// `initVals`: any non-token type.
    pub fn init_vals(self, cx: &Context) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(self.0.operand_range(cx, "initVals")) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `region`.
    pub fn region(self) -> RegionId { self.0.regions()[0] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, lower_bound: &[ValueId], upper_bound: &[ValueId], step: &[ValueId], init_vals: &[ValueId], results: &[Type], region: RegionId) -> OpState { OpState::new(cx.name("scf.parallel"), loc).operands(lower_bound).operands(upper_bound).operands(step).operands(init_vals).sizes(cx, "operandSegmentSizes", &[lower_bound.len(), upper_bound.len(), step.len(), init_vals.len()]).results(results).regions(&[region]).with_defaults(cx) }
}

/// `scf.reduce`: reduce operation for scf.parallel.
#[derive(Clone, Copy)]
pub struct ReduceOp<'a>(pub OpRef<'a>);

impl<'a> ReduceOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::Reduce(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `operands`: any non-token type.
    pub fn operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// `reductions`.
    pub fn reductions(self) -> &'a [RegionId] { &self.0.regions()[0..] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, operands: &[ValueId], reductions: &[RegionId]) -> OpState { OpState::new(cx.name("scf.reduce"), loc).operands(operands).regions(reductions).with_defaults(cx) }
}

/// `scf.reduce.return`: terminator for reduce operation.
#[derive(Clone, Copy)]
pub struct ReduceReturnOp<'a>(pub OpRef<'a>);

impl<'a> ReduceReturnOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::ReduceReturn(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `result`: any non-token type.
    pub fn result(self) -> ValueId { self.0.operand(0) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, result: ValueId) -> OpState { OpState::new(cx.name("scf.reduce.return"), loc).operands(&[result]).with_defaults(cx) }
}

/// `scf.while`: a generic 'while' loop.
#[derive(Clone, Copy)]
pub struct WhileOp<'a>(pub OpRef<'a>);

impl<'a> WhileOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::While(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `inits`: any non-token type.
    pub fn inits(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.results_in(0..self.0.results().len()) }
    /// `before`.
    pub fn before(self) -> RegionId { self.0.regions()[0] }
    /// `after`.
    pub fn after(self) -> RegionId { self.0.regions()[1] }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, inits: &[ValueId], results: &[Type], before: RegionId, after: RegionId) -> OpState { OpState::new(cx.name("scf.while"), loc).operands(inits).results(results).regions(&[before]).regions(&[after]).with_defaults(cx) }
}

/// `scf.yield`: loop yield and termination operation.
#[derive(Clone, Copy)]
pub struct YieldOp<'a>(pub OpRef<'a>);

impl<'a> YieldOp<'a> {
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {
        if let Some(Scf::Yield(op)) = Scf::view(cx, op) { Some(op) } else { None }
    }
    /// `results`: any non-token type.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> { self.0.operands_in(0..self.0.operands().len()) }
    /// Makes one. [`OpState::set`] adds what can be left out.
    pub fn make(cx: &Context, loc: Loc, results: &[ValueId]) -> OpState { OpState::new(cx.name("scf.yield"), loc).operands(results).with_defaults(cx) }
}
