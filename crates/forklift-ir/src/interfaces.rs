//! What an operation answers to the questions that checks and passes ask about any operation.
//!
//! An answer that a declaration can give is there. The others are functions in [`Interfaces`]. The
//! checks and their messages follow `mlir/lib/Interfaces/*.cpp` of LLVM 23.1.4.

use std::ops::Range;

use crate::body::{OpId, OpRef, ValueId};
use crate::context::Context;
use crate::data::{Attr, Signature, Type};
use crate::dialect::Trait;
use crate::location::Checked;
use crate::symbol::SymbolTable;

/// The operands that a block gets when it is jumped to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed {
    /// How many of the block's first arguments the jump itself makes.
    pub made: usize,
    /// The operands that become the arguments after those.
    pub operands: Range<usize>,
}

impl From<Range<usize>> for Passed {
    /// Only operands, all of whose arguments come from the operation.
    fn from(operands: Range<usize>) -> Self {
        Self { made: 0, operands }
    }
}

/// Where control goes next in an operation with regions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    /// To the start of the region with this number.
    Region(usize),
    /// On to what comes after the operation, whose results get their values now.
    After,
}

/// How control and values move between an operation and its regions.
#[derive(Clone)]
pub struct RegionBranch {
    /// Where control can go first. An operand that is known has its value in the list.
    pub entry: FindNext,
    /// Where control can go from the end of the region with this number.
    pub onward: fn(&Context, OpRef<'_>, usize) -> Vec<Next>,
    /// The operands that go to where control goes first.
    pub operands: fn(&Context, OpRef<'_>, Next) -> Range<usize>,
    /// The values that they become, as do the operands of the operation that ends a region.
    pub inputs: fn(&Context, OpRef<'_>, Next) -> Vec<ValueId>,
}

/// What the operation that ends a region does with its operands.
#[derive(Clone)]
pub struct RegionEnd {
    /// The operands that go on to where control goes.
    pub operands: fn(&Context, OpRef<'_>, Next) -> Range<usize>,
    /// Where control goes, if known operands can tell more than the operation around it.
    pub next: Option<FindNext>,
}

/// Finds where control goes when some operands are known.
pub type FindNext = fn(&Context, OpRef<'_>, &[Option<Attr>]) -> Vec<Next>;

/// Tells whether values of these types can be cast to those.
pub type FitsCast = fn(&Context, &[Type], &[Type]) -> bool;

/// Gives names to values.
pub type SetName<'a> = &'a mut dyn FnMut(ValueId, &str);

/// Functions that answer for one kind of operation. One that is missing says that the operation
/// doesn't have the interface.
#[derive(Clone, Default)]
pub struct Interfaces {
    /// Names for results.
    pub result_names: Option<fn(&Context, OpRef<'_>, SetName<'_>)>,
    /// What the block with this number among the successors gets.
    pub branch: Option<fn(&Context, OpRef<'_>, usize) -> Passed>,
    /// How control moves between its regions.
    pub region_branch: Option<RegionBranch>,
    /// What it does as the end of a region. A `ReturnLike` operation passes on all operands.
    pub region_end: Option<RegionEnd>,
    /// What it takes and gives as a function.
    pub function: Option<fn(&Context, OpRef<'_>) -> Option<Signature>>,
    /// Whether it can cast these types to those.
    pub cast: Option<FitsCast>,
    /// Checks the symbols that it names.
    pub symbol_uses: Option<fn(&Context, OpRef<'_>, &SymbolTable<'_>) -> Checked>,
}

impl RegionEnd {
    /// Passes on all operands, wherever control goes.
    #[must_use]
    pub fn all() -> Self {
        Self { operands: |_, op, _| 0..op.operands().len(), next: None }
    }
}

impl<'a> OpRef<'a> {
    fn interfaces(self, cx: &'a Context) -> Option<&'a Interfaces> {
        self.def(cx).map(|def| &def.interfaces)
    }
    /// The operands with these numbers.
    #[must_use]
    pub fn operands_in(self, range: Range<usize>) -> Vec<ValueId> {
        self.operands().skip(range.start).take(range.len()).collect()
    }
    /// The operands or results that a name in the declaration stands for.
    #[must_use]
    pub fn operand_range(self, cx: &Context, name: &str) -> Range<usize> {
        let shape = self.def(cx).and_then(|def| def.shape.as_ref());
        let at = shape.and_then(|shape| shape.operands.iter().position(|slot| slot.name == name));
        let groups = shape.and_then(|shape| shape.operand_groups(cx, self));
        groups.zip(at).map_or(0..0, |(mut groups, at)| groups.swap_remove(at))
    }
    /// What the block with this number among the successors gets.
    #[must_use]
    pub fn passed_to(self, cx: &'a Context, number: usize) -> Option<Passed> {
        self.interfaces(cx)?.branch.map(|branch| branch(cx, self, number))
    }
    /// How control moves between its regions, if it says so.
    #[must_use]
    pub fn region_branch(self, cx: &'a Context) -> Option<&'a RegionBranch> {
        self.interfaces(cx)?.region_branch.as_ref()
    }
    /// What it does as the end of a region, if it says so.
    #[must_use]
    pub fn region_end(self, cx: &'a Context) -> Option<RegionEnd> {
        let def = self.def(cx)?;
        let all = || def.has(Trait::ReturnLike).then(RegionEnd::all);
        def.interfaces.region_end.clone().or_else(all)
    }
    /// What it takes and gives, if it is a function.
    #[must_use]
    pub fn signature(self, cx: &'a Context) -> Option<Signature> {
        self.interfaces(cx)?.function.and_then(|function| function(cx, self))
    }
    /// The operations that end the blocks of a region and lead out of it, with their number of the
    /// region.
    #[must_use]
    pub fn region_ends(self, cx: &'a Context) -> Vec<(usize, OpId)> {
        let mut ends = Vec::new();
        for (number, &region) in self.regions().iter().enumerate() {
            let last = self.body.region_blocks(region).filter_map(|block| self.body.last_op(block));
            let leads_out = |op: &OpId| Self { id: *op, ..self }.region_end(cx).is_some();
            ends.extend(last.filter(leads_out).map(|op| (number, op)));
        }
        ends
    }
}

/// Checks what the interfaces of an operation ask for, before the operations inside are checked.
pub(crate) fn check(cx: &Context, op: OpRef<'_>) -> Checked {
    let Some(def) = op.def(cx) else { return Ok(()) };
    if let Some(cast) = def.interfaces.cast {
        check_cast(cx, op, cast)?;
    }
    if def.interfaces.function.is_some() {
        crate::function::check(cx, op)?;
    }
    if def.interfaces.branch.is_some() {
        for number in 0..op.successors().len() {
            check_branch(cx, op, number)?;
        }
    }
    let names = def.shape.iter().flat_map(|shape| &shape.interfaces);
    if names.into_iter().any(|name| name == "WeightedBranchOpInterface") {
        check_weights(cx, op, op.successors().len(), ("branch", "successors"))?;
    }
    Ok(())
}

fn check_cast(cx: &Context, op: OpRef<'_>, fits: FitsCast) -> Checked {
    let (from, to): (Vec<_>, Vec<_>) = (op.operand_types().collect(), op.result_types().collect());
    if to.is_empty() {
        return Err(op.op_error(cx, "expected at least one result for cast operation"));
    }
    if fits(cx, &from, &to) {
        return Ok(());
    }
    let shown =
        |types: &[Type]| types.iter().map(|&ty| cx.quoted(ty)).collect::<Vec<_>>().join(", ");
    let operands = match &from[..] {
        [] => "s []".to_owned(),
        [one] => format!(" {}", cx.quoted(*one)),
        several => format!("s {}", shown(several)),
    };
    let plural = if to.len() == 1 { "" } else { "s" };
    let to = shown(&to);
    let message =
        format!("operand type{operands} and result type{plural} {to} are cast incompatible");
    Err(op.op_error(cx, &message))
}

fn check_branch(cx: &Context, op: OpRef<'_>, number: usize) -> Checked {
    let Some(passed) = op.passed_to(cx, number) else { return Ok(()) };
    let args = op.body.args(op.successors()[number]);
    let count = passed.made + passed.operands.len();
    if count != args.len() {
        let message = format!(
            "branch has {count} operands for successor #{number}, but target block has {}",
            args.len()
        );
        return Err(op.error(cx, &message));
    }
    let made = passed.made;
    let values = op.operands_in(passed.operands);
    let differs = |(&value, &arg)| op.body.type_of(value) != op.body.type_of(arg);
    let Some(at) = values.iter().zip(&args[made..]).position(differs) else { return Ok(()) };
    let at = made + at;
    let message = format!("type mismatch for bb argument #{at} of successor #{number}");
    Err(op.error(cx, &message))
}

/// Checks weights of branches. What they are for comes in two words: one is weighted, and there have
/// to be as many as of the other.
fn check_weights(cx: &Context, op: OpRef<'_>, count: usize, words: (&str, &str)) -> Checked {
    let weights = op.attr(cx, "branch_weights").and_then(|weights| cx.as_ints(weights));
    let weights = weights.unwrap_or_default();
    if weights.is_empty() {
        return Ok(());
    }
    if weights.len() != count {
        let message = format!(
            "expects number of {} weights to match number of {}: {} vs {count}",
            words.0,
            words.1,
            weights.len()
        );
        return Err(op.error(cx, &message));
    }
    if weights.iter().all(|&weight| weight == 0) {
        return Err(op.error(cx, "branch weights cannot all be zero"));
    }
    Ok(())
}

/// Checks that what goes from one region to the next, and out of the last, has the right types.
pub(crate) fn check_regions(cx: &Context, op: OpRef<'_>) -> Checked {
    let Some(flow) = op.region_branch(cx) else { return Ok(()) };
    let unknown = vec![None; op.operands().len()];
    for next in (flow.entry)(cx, op, &unknown) {
        check_edge(cx, op, None, next)?;
    }
    for (number, end) in op.region_ends(cx) {
        for next in (flow.onward)(cx, op, number) {
            check_edge(cx, op, Some(OpRef { id: end, ..op }), next)?;
        }
    }
    Ok(())
}

/// Checks one way that control can take: from the operation itself or from the end of a region.
fn check_edge(cx: &Context, op: OpRef<'_>, from: Option<OpRef<'_>>, to: Next) -> Checked {
    let Some(flow) = op.region_branch(cx) else { return Ok(()) };
    let range = match from {
        None => (flow.operands)(cx, op, to),
        Some(end) => end.region_end(cx).map_or(0..0, |rule| (rule.operands)(cx, end, to)),
    };
    let operands = from.unwrap_or(op).operands_in(range);
    let types = |values: Vec<ValueId>| values.iter().map(|&v| op.body.type_of(v)).collect();
    let Some(problem) = misfit(cx, types(operands), types((flow.inputs)(cx, op, to))) else {
        return Ok(());
    };
    let source = match from {
        None => "parent".to_owned(),
        Some(end) => format!("Operation {}", cx.op_name(end.name())),
    };
    let target = match to {
        Next::Region(number) => format!("Region #{number}"),
        Next::After => format!("Operation {}", cx.op_name(op.name())),
    };
    let message = format!("along control flow edge from {source} to {target}: {problem}");
    Err(op.op_error(cx, &message).note(from.unwrap_or(op).loc(), "region branch point"))
}

/// Says why values of these types can't become others of those types, if they can't.
fn misfit(cx: &Context, operands: Vec<Type>, inputs: Vec<Type>) -> Option<String> {
    if operands.len() != inputs.len() {
        return Some(format!(
            "region branch point has {} operands, but region successor needs {} inputs",
            operands.len(),
            inputs.len()
        ));
    }
    let mut pairs = operands.into_iter().zip(inputs).enumerate();
    let (at, (operand, input)) = pairs.find(|(_, (operand, input))| operand != input)?;
    Some(format!(
        "successor operand type #{at} {} should match successor input type #{at} {}",
        cx.quoted(operand),
        cx.quoted(input)
    ))
}
