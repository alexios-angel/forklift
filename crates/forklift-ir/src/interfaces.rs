//! What an operation answers to the questions that checks and passes ask about any operation.
//!
//! An answer that a declaration can give is there. The others are functions in [`Interfaces`]. The
//! checks and their messages follow `mlir/lib/Interfaces/*.cpp` of LLVM 23.1.4.

use std::ops::Range;

use crate::body::{Body, OpId, OpRef, RegionId, ValueId};
use crate::context::Context;
use crate::data::{Attr, DYNAMIC, Sign, Signature, Type, TypeData};
use crate::declare::Count;
use crate::dialect::Trait;
use crate::effects::{Early, Touch};
use crate::location::Checked;
use crate::symbol::SymbolTable;

/// The operands that a block gets when it is jumped to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed {
    /// How many of the block's first arguments the jump itself makes.
    pub made: usize,
    /// The operands that become the arguments after those.
    pub operands: Range<usize>,
    /// The name in the declaration that these operands belong to.
    pub slot: &'static str,
    /// The number of their group, if the name stands for several.
    pub group: Option<usize>,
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
    /// Whether a value of the first type can become one of the second. Mostly they are the same.
    pub fits: fn(&Context, Type, Type) -> bool,
    /// Whether each region is known to run at most once each time that the operation does.
    pub once: bool,
}

/// One way that control can take, with the values that it takes along.
#[derive(Clone, Debug)]
pub struct Edge {
    /// The operation itself, or one that ends a region of it.
    pub from: OpId,
    /// Its operands that go along.
    pub operands: Range<usize>,
    /// Where control goes.
    pub to: Next,
    /// The values that the operands become.
    pub inputs: Vec<ValueId>,
}

/// What the operation that ends a region does with its operands.
#[derive(Clone)]
pub struct RegionEnd {
    /// The operands that go on to where control goes.
    pub operands: fn(&Context, OpRef<'_>, Next) -> Range<usize>,
    /// Where control goes, if known operands can tell more than the operation around it.
    pub next: Option<FindNext>,
}

/// What a loop says about itself.
#[derive(Clone, Default, Debug)]
pub struct Loop {
    /// The arguments of its regions that count, if it has such.
    pub counters: Vec<ValueId>,
    /// Whether these can have any signless integer type, and not only `index`.
    pub counts_in_integers: bool,
    /// The operands that are the first values of what goes from round to round.
    pub inits: Range<usize>,
    /// The arguments that hold these values in each round.
    pub carried: Vec<ValueId>,
    /// What the end of a round gives for the next, if it gives anything.
    pub yielded: Vec<ValueId>,
    /// Whether the results are the values that were carried last.
    pub gives_carried: bool,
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
    /// Names for the arguments of the blocks in a region.
    pub argument_names: Option<fn(&Context, OpRef<'_>, RegionId, SetName<'_>)>,
    /// The name of the block with this number in a region.
    pub block_name: Option<fn(usize) -> String>,
    /// What the block with this number among the successors gets.
    pub branch: Option<fn(&Context, OpRef<'_>, usize) -> Passed>,
    /// What it does to memory, if its declaration can't say.
    pub effects: Option<fn(&Context, OpRef<'_>) -> Vec<Touch>>,
    /// Whether it can be done early, if that depends on its parts.
    pub early: Option<fn(&Context, OpRef<'_>) -> Early>,
    /// How control moves between its regions.
    pub region_branch: Option<RegionBranch>,
    /// What it does as the end of a region. A `ReturnLike` operation passes on all operands.
    pub region_end: Option<RegionEnd>,
    /// What it says about itself as a loop.
    pub looping: Option<fn(&Context, OpRef<'_>) -> Loop>,
    /// The operands that it writes its results into.
    pub destinations: Option<fn(&Context, OpRef<'_>) -> Range<usize>>,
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
    /// The operands with a name in the declaration, as what a jump passes on.
    #[must_use]
    pub fn passes(self, cx: &Context, slot: &'static str) -> Passed {
        Passed { made: 0, operands: self.operand_range(cx, slot), slot, group: None }
    }
    /// One group of the operands with a name that stands for several groups.
    #[must_use]
    pub fn passes_group(self, cx: &Context, slot: &'static str, group: usize) -> Passed {
        let mut passed = self.passes(cx, slot);
        let sizes = self.group_sizes(cx, slot).map(|(_, sizes)| sizes).unwrap_or_default();
        let size = |&size: &i64| usize::try_from(size).unwrap_or(0);
        let start = passed.operands.start + sizes.iter().take(group).map(size).sum::<usize>();
        passed.operands = start..start + sizes.get(group).map_or(0, size);
        passed.group = Some(group);
        passed
    }
    /// The attribute with the sizes of the groups that a name stands for, and the sizes.
    fn group_sizes(self, cx: &'a Context, slot: &str) -> Option<(&'a str, Vec<i64>)> {
        let shape = self.def(cx)?.shape.as_ref()?;
        let slot = shape.operands.iter().find(|one| one.name == slot)?;
        let Count::Groups(name) = &slot.count else { return None };
        Some((name, self.ints(cx, name)))
    }
    fn interfaces(self, cx: &'a Context) -> Option<&'a Interfaces> {
        self.def(cx).map(|def| &def.interfaces)
    }
    /// The operands that a name in the declaration stands for.
    #[must_use]
    pub fn operand_range(self, cx: &Context, name: &str) -> Range<usize> {
        let shape = self.def(cx).and_then(|def| def.shape.as_ref());
        let at = shape.and_then(|shape| shape.operands.iter().position(|slot| slot.name == name));
        let groups = shape.and_then(|shape| shape.operand_groups(cx, self));
        groups.zip(at).map_or(0..0, |(mut groups, at)| groups.swap_remove(at))
    }
    /// The results that a name in the declaration stands for.
    #[must_use]
    pub fn result_range(self, cx: &Context, name: &str) -> Range<usize> {
        let shape = self.def(cx).and_then(|def| def.shape.as_ref());
        let at = shape.and_then(|shape| shape.results.iter().position(|slot| slot.name == name));
        let groups = shape.and_then(|shape| shape.result_groups(cx, self));
        groups.zip(at).map_or(0..0, |(mut groups, at)| groups.swap_remove(at))
    }
    /// The attribute that it gives as a constant, if it is one.
    #[must_use]
    pub fn constant(self, cx: &Context) -> Option<Attr> {
        if self.def(cx)?.has(Trait::ConstantLike) { self.attr(cx, "value") } else { None }
    }
    /// What it says about itself as a loop, if it is one.
    #[must_use]
    pub fn looping(self, cx: &'a Context) -> Option<Loop> {
        self.interfaces(cx)?.looping.map(|looping| looping(cx, self))
    }
    /// What the block with this number among the successors gets.
    #[must_use]
    pub fn passed_to(self, cx: &'a Context, number: usize) -> Option<Passed> {
        self.interfaces(cx)?.branch.map(|branch| branch(cx, self, number))
    }
    /// The argument of a block that an operand becomes, if the operation is a jump that passes it on.
    #[must_use]
    pub fn argument_for(self, cx: &'a Context, operand: usize) -> Option<ValueId> {
        let found = (0..self.successors().len()).find_map(|number| {
            let passed = self.passed_to(cx, number)?;
            let at = passed.operands.contains(&operand).then(|| operand - passed.operands.start)?;
            Some((number, passed.made + at))
        });
        found.map(|(number, at)| self.body.args(self.successors()[number])[at])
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
    /// All ways that control can take from it and its regions, if it says so.
    #[must_use]
    pub fn edges(self, cx: &'a Context) -> Vec<Edge> {
        let Some(flow) = self.region_branch(cx) else { return Vec::new() };
        let edge = |from: OpId, operands, to| Edge {
            from,
            operands,
            to,
            inputs: (flow.inputs)(cx, self, to),
        };
        let unknown = vec![None; self.operands().len()];
        let entries = (flow.entry)(cx, self, &unknown).into_iter();
        let mut edges: Vec<_> =
            entries.map(|to| edge(self.id, (flow.operands)(cx, self, to), to)).collect();
        for (number, end) in self.region_ends(cx) {
            let this = Self { id: end, ..self };
            let Some(rule) = this.region_end(cx) else { continue };
            let onward = (flow.onward)(cx, self, number).into_iter();
            edges.extend(onward.map(|to| edge(end, (rule.operands)(cx, this, to), to)));
        }
        edges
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

impl Body {
    /// Sets the operands that an operation passes to the block with this number among its successors.
    ///
    /// # Panics
    /// If the operation doesn't say what it passes.
    pub fn set_passed(&mut self, cx: &Context, op: OpId, number: usize, values: &[ValueId]) {
        let this = OpRef { body: self, id: op };
        let passed = this.passed_to(cx, number).expect("an operation that says what it passes");
        let mut operands: Vec<_> = this.operands().collect();
        let change = count_of(values.len()) - count_of(passed.operands.len());
        let mut sizes = this.sizes_with(cx, &passed, change);
        operands.splice(passed.operands, values.iter().copied());
        self.set_operands(op, &operands);
        for (name, sizes) in sizes.drain(..) {
            self.set_attr(cx, op, &name, cx.i32_array(&sizes));
        }
    }
    /// The attribute that a value always is, if a constant makes it.
    ///
    /// `"test.constant"() {value = 1 : i64} : () -> i32` is allowed, but nobody can say which `i32` it
    /// is. So there is no answer if the attribute has another type than the value.
    #[must_use]
    pub fn constant(&self, cx: &Context, value: ValueId) -> Option<Attr> {
        let attr = self.op(self.maker(value)?).constant(cx)?;
        let fits = cx.attr_type(attr).is_none_or(|ty| ty == self.type_of(value));
        fits.then_some(attr)
    }
}

fn count_of(size: usize) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

impl OpRef<'_> {
    /// The attributes with sizes that change when a jump passes on more or fewer operands.
    fn sizes_with(self, cx: &Context, passed: &Passed, change: i64) -> Vec<(String, Vec<i32>)> {
        let mut changed = Vec::new();
        let mut add = |name: &str, mut sizes: Vec<i64>, at: usize| {
            sizes[at] += change;
            let sizes = sizes.into_iter().map(|size| i32::try_from(size).unwrap_or(i32::MAX));
            changed.push((name.to_owned(), sizes.collect()));
        };
        let shape = self.def(cx).and_then(|def| def.shape.as_ref());
        let at =
            shape.and_then(|shape| shape.operands.iter().position(|one| one.name == passed.slot));
        if let Some(at) =
            at.filter(|_| shape.is_some_and(|shape| shape.has(Trait::OperandSegments)))
        {
            add("operandSegmentSizes", self.ints(cx, "operandSegmentSizes"), at);
        }
        if let Some(((name, sizes), group)) = self.group_sizes(cx, passed.slot).zip(passed.group) {
            add(name, sizes, group);
        }
        changed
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
    let shape = def.shape.as_deref();
    if shape.is_some_and(|shape| shape.has_interface("WeightedBranchOpInterface")) {
        check_weights(cx, op, op.successors().len(), ("branch", "successors"))?;
    }
    Ok(())
}

/// Checks numbers of which some are values: how many there have to be, the numbers with [`DYNAMIC`]
/// for each value, and how many values there are. The name is for errors.
///
/// # Errors
/// What is wrong with them.
pub fn check_index_list(
    cx: &Context,
    op: OpRef<'_>,
    name: &str,
    count: usize,
    numbers: &[i64],
    values: usize,
) -> Checked {
    let wanted = numbers.iter().filter(|&&number| number == DYNAMIC).count();
    let message = if numbers.len() != count {
        format!("expected {count} {name} values, got {}", numbers.len())
    } else if values != wanted {
        format!("expected {wanted} dynamic {name} values")
    } else {
        return Ok(());
    };
    Err(op.error(cx, &message))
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
    let values: Vec<_> = op.operands_in(passed.operands).collect();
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

/// Checks what the interfaces of an operation ask for, after the operations inside are checked.
pub(crate) fn check_whole(cx: &Context, op: OpRef<'_>) -> Checked {
    let Some(shape) = op.def(cx).and_then(|def| def.shape.as_ref()) else { return Ok(()) };
    for name in &shape.interfaces {
        match name.as_str() {
            "LoopLikeOpInterface" => check_loop(cx, op)?,
            "RegionBranchOpInterface" => check_flow(cx, op)?,
            "DestinationStyleOpInterface" => check_destinations(cx, op)?,
            _ => {}
        }
    }
    Ok(())
}

/// Checks a loop. The types of what goes from round to round are left to [`check_flow`], because
/// every loop here says how control moves.
fn check_loop(cx: &Context, op: OpRef<'_>) -> Checked {
    let Some(about) = op.looping(cx) else { return Ok(()) };
    let (inits, carried, yielded) = (about.inits.len(), about.carried.len(), about.yielded.len());
    let results = if about.gives_carried { op.results().len() } else { carried };
    let problem = if inits != carried {
        format!("different number of inits and region iter_args: {inits} != {carried}")
    } else if yielded != 0 && carried != yielded {
        format!("different number of region iter_args and yielded values: {carried} != {yielded}")
    } else if results != carried {
        format!("different number of loop results and region iter_args: {results} != {carried}")
    } else {
        let is_right = |ty| match cx.type_data(ty) {
            TypeData::Index => true,
            TypeData::Integer { sign: Sign::None, .. } => about.counts_in_integers,
            _ => false,
        };
        let mut counters = about.counters.iter().map(|&value| op.body.type_of(value)).enumerate();
        let Some((at, ty)) = counters.find(|&(_, ty)| !is_right(ty)) else { return Ok(()) };
        format!("{at}-th induction variable has invalid type: {}", cx.quoted(ty))
    };
    Err(op.op_error(cx, &problem))
}

/// Checks that the results have the types of the tensors that they are written into.
fn check_destinations(cx: &Context, op: OpRef<'_>) -> Checked {
    let find = op.interfaces(cx).and_then(|interfaces| interfaces.destinations);
    let Some(range) = find.map(|find| find(cx, op)) else { return Ok(()) };
    let tensors = tensors_among(cx, op, range.clone())?;
    let count = op.result_types().filter(|&ty| is_tensor(cx, ty)).count();
    if count != tensors.len() {
        let message = format!(
            "expected the number of tensor results ({count}) to be equal to the number of output \
             tensors ({})",
            tensors.len()
        );
        return Err(op.op_error(cx, &message));
    }
    let tied = |number: usize| op.result_types().nth(number - range.start);
    let differs = |&&(number, ty): &&(usize, Type)| tied(number).is_some_and(|result| result != ty);
    let Some(&(number, ty)) = tensors.iter().find(differs) else { return Ok(()) };
    let result = tied(number).map_or(String::new(), |result| cx.quoted(result));
    let message = format!(
        "expected type of operand #{number} ({}) to match type of corresponding result ({result})",
        cx.quoted(ty)
    );
    Err(op.op_error(cx, &message))
}

fn is_tensor(cx: &Context, ty: Type) -> bool {
    matches!(cx.type_data(ty), TypeData::Tensor { .. } | TypeData::UnrankedTensor { .. })
}

/// The numbers and types of the operands that are tensors. The others have to be memrefs.
fn tensors_among(
    cx: &Context,
    op: OpRef<'_>,
    mut numbers: Range<usize>,
) -> Checked<Vec<(usize, Type)>> {
    let ty = |number| op.body.type_of(op.operand(number));
    let is_memref =
        |ty| matches!(cx.type_data(ty), TypeData::MemRef { .. } | TypeData::UnrankedMemRef { .. });
    let tensors = numbers.clone().map(|number| (number, ty(number)));
    let tensors = tensors.filter(|&(_, ty)| is_tensor(cx, ty)).collect();
    match numbers.find(|&number| !is_tensor(cx, ty(number)) && !is_memref(ty(number))) {
        Some(number) => {
            let message = format!("expected that operand #{number} is a tensor or a memref");
            Err(op.op_error(cx, &message))
        }
        None => Ok(tensors),
    }
}

/// Checks that what goes from one region to the next, and out of the last, has the right types.
fn check_flow(cx: &Context, op: OpRef<'_>) -> Checked {
    op.edges(cx).into_iter().try_for_each(|edge| check_edge(cx, op, edge))
}

/// Checks one way that control can take: from the operation itself or from the end of a region.
fn check_edge(cx: &Context, op: OpRef<'_>, edge: Edge) -> Checked {
    let Some(flow) = op.region_branch(cx) else { return Ok(()) };
    let from = OpRef { id: edge.from, ..op };
    let types = |values: Vec<ValueId>| values.iter().map(|&v| op.body.type_of(v)).collect();
    let operands = types(from.operands_in(edge.operands).collect());
    let Some(problem) = misfit(cx, flow, operands, types(edge.inputs)) else { return Ok(()) };
    let source = if edge.from == op.id {
        "parent".to_owned()
    } else {
        format!("Operation {}", cx.op_name(from.name()))
    };
    let target = match edge.to {
        Next::Region(number) => format!("Region #{number}"),
        Next::After => format!("Operation {}", cx.op_name(op.name())),
    };
    let message = format!("along control flow edge from {source} to {target}: {problem}");
    Err(op.op_error(cx, &message).note(from.loc(), "region branch point"))
}

/// Says why values of these types can't become others of those types, if they can't.
fn misfit(
    cx: &Context,
    flow: &RegionBranch,
    operands: Vec<Type>,
    inputs: Vec<Type>,
) -> Option<String> {
    if operands.len() != inputs.len() {
        return Some(format!(
            "region branch point has {} operands, but region successor needs {} inputs",
            operands.len(),
            inputs.len()
        ));
    }
    let mut pairs = operands.into_iter().zip(inputs).enumerate();
    let (at, (operand, input)) = pairs.find(|&(_, (from, to))| !(flow.fits)(cx, from, to))?;
    Some(format!(
        "successor operand type #{at} {} should match successor input type #{at} {}",
        cx.quoted(operand),
        cx.quoted(input)
    ))
}
