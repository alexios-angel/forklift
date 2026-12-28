//! Patterns for any operation that says how values move between it and its regions.
//!
//! They follow `mlir/lib/Interfaces/ControlFlowInterfaces.cpp` of LLVM 23.1.4. An *input* is an
//! argument of a region or a result that gets its value when control moves. What gives it the value
//! is an operand of the operation, or of one that ends a region.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::body::{OpId, OpRef, Place, Source, ValueId};
use crate::context::Context;
use crate::data::Attr;
use crate::dialect::Trait;
use crate::interfaces::{Edge, Next};
use crate::rewrite::{Pattern, Rewriter};

/// Patterns that need fewer inputs, for the operations with a name.
#[must_use]
pub fn fewer_inputs(op: &str) -> [Pattern; 3] {
    [
        Pattern::new("MakeRegionBranchOpSuccessorInputsDead", op, use_only_source),
        Pattern::new("RemoveDuplicateSuccessorInputUses", op, use_first_of_equals),
        Pattern::new("RemoveDeadRegionBranchOpSuccessorInputs", op, erase_unused),
    ]
}

/// A pattern that puts the regions in the place of the operation, if control can take only one way
/// through them and comes to each at most once. The test can refuse an operation. The last function
/// gives the value of an argument that isn't an input, such as the counter of a loop.
pub fn inline_only_way(
    op: &str,
    accept: fn(&Context, OpRef<'_>) -> bool,
    other: Option<fn(OpRef<'_>) -> ValueId>,
) -> Pattern {
    Pattern::new("InlineRegionBranchOp", op, move |rw, op| {
        accept(rw.cx, rw.op(op)).then(|| inline(rw, op, other))?
    })
}

/// Where each input gets its values.
struct Flow {
    inputs: Vec<ValueId>,
    /// The operands that become an input, each as an operation and the number of its operand.
    from: FxHashMap<ValueId, Vec<(OpId, usize)>>,
}

impl Flow {
    fn of(cx: &Context, op: OpRef<'_>) -> Self {
        let mut flow = Self { inputs: Vec::new(), from: FxHashMap::default() };
        op.edges(cx).into_iter().for_each(|edge| flow.add(edge));
        flow
    }
    fn add(&mut self, edge: Edge) {
        for (operand, input) in edge.operands.zip(edge.inputs) {
            let from = self.from.entry(input).or_default();
            if from.is_empty() {
                self.inputs.push(input);
            }
            from.push((edge.from, operand));
        }
    }
    /// The only value from elsewhere that an input can have, perhaps by way of other inputs.
    fn only_source(&self, rw: &Rewriter<'_>, input: ValueId) -> Option<ValueId> {
        let mut found = None;
        let mut seen = FxHashSet::default();
        let mut todo = vec![input];
        while let Some(value) = todo.pop() {
            if let Some(from) = self.from.get(&value) {
                let values = from.iter().map(|&(op, at)| rw.body.operand(op, at));
                todo.extend(values.filter(|&value| seen.insert(value)));
            } else if *found.get_or_insert(value) != value {
                return None;
            }
        }
        found
    }
    /// The inputs that have to stay: those with a use, and those that get their value from the same
    /// operand as one that stays.
    fn needed(&self, rw: &Rewriter<'_>) -> FxHashSet<ValueId> {
        let mut together: FxHashMap<(OpId, usize), Vec<ValueId>> = FxHashMap::default();
        for (&input, from) in &self.from {
            from.iter().for_each(|&operand| together.entry(operand).or_default().push(input));
        }
        let used = self.inputs.iter().copied().filter(|&input| !rw.body.is_unused(input));
        let mut needed: FxHashSet<_> = used.collect();
        loop {
            let before = needed.len();
            let stay = |inputs: &&Vec<_>| inputs.iter().any(|input| needed.contains(input));
            let more: Vec<_> = together.values().filter(stay).flatten().copied().collect();
            needed.extend(more);
            if needed.len() == before {
                return needed;
            }
        }
    }
}

/// Uses a value from elsewhere for an input that can have no other.
fn use_only_source(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let flow = Flow::of(rw.cx, rw.op(op));
    let mut changed = false;
    for &input in &flow.inputs {
        if rw.body.is_unused(input) {
            continue;
        }
        let source = flow.only_source(rw, input);
        if let Some(source) = source.filter(|&source| can_stand_for(rw, op, source, input)) {
            rw.replace_uses(input, source);
            changed = true;
        }
    }
    changed.then_some(())
}

/// Whether a value that is passed on to an input is known where the input is used.
fn can_stand_for(rw: &Rewriter<'_>, op: OpId, value: ValueId, input: ValueId) -> bool {
    let region = rw.body.home(value).and_then(|block| rw.body.region_of(block));
    if region.and_then(|region| rw.body.owner(region)) != Some(op) {
        return true;
    }
    // It comes from inside. So it has to be another argument of the same block.
    let source = rw.body.source(input);
    matches!(source, Source::Block(_)) && source == rw.body.source(value)
}

/// Uses one input for all others that get the same values from the same places.
fn use_first_of_equals(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let flow = Flow::of(rw.cx, rw.op(op));
    // The first one is always the one that stays. So what belongs together goes together.
    let mut inputs = flow.inputs.clone();
    inputs.sort_by_key(|&input| rw.body.index(input));
    let mut first_with: FxHashMap<_, ValueId> = FxHashMap::default();
    let mut changed = false;
    for input in inputs {
        let given = flow.from[&input].iter().map(|&(from, at)| (from, rw.body.operand(from, at)));
        let mut given: Vec<_> = given.collect();
        given.sort_unstable();
        let first =
            *first_with.entry((rw.body.home(input), is_result(rw, input), given)).or_insert(input);
        if first != input && !rw.body.is_unused(input) {
            rw.replace_uses(input, first);
            changed = true;
        }
    }
    changed.then_some(())
}

fn is_result(rw: &Rewriter<'_>, value: ValueId) -> bool {
    rw.body.maker(value).is_some()
}

/// Erases the inputs that nothing needs, with the operands that they get their values from.
fn erase_unused(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let flow = Flow::of(rw.cx, rw.op(op));
    let needed = flow.needed(rw);
    let gone: Vec<_> = flow.inputs.iter().filter(|input| !needed.contains(input)).collect();
    if gone.is_empty() {
        return None;
    }
    let operands: FxHashSet<_> = gone.iter().flat_map(|input| flow.from[input].clone()).collect();
    let mut givers: Vec<_> = operands.iter().map(|&(giver, _)| giver).collect();
    givers.sort_unstable();
    givers.dedup();
    for giver in givers {
        let all = rw.body.operands(giver).enumerate();
        let stay = all.filter(|&(at, _)| !operands.contains(&(giver, at)));
        let stay: Vec<_> = stay.map(|(_, value)| value).collect();
        rw.modify(giver, |body| body.set_operands(giver, &stay));
    }
    for &&input in &gone {
        if let Source::Block(block) = rw.body.source(input) {
            rw.modify(op, |body| body.erase_arg(block, body.index(input)));
        }
    }
    if gone.iter().any(|&&input| is_result(rw, input)) {
        rw.remake_without(op, |result| {
            !needed.contains(&result) && flow.from.contains_key(&result)
        });
    }
    Some(())
}

/// Where control goes one after the other, if there is only one way.
fn only_way(cx: &Context, op: OpRef<'_>) -> Option<Vec<Next>> {
    let known = |op: OpRef<'_>| -> Vec<Option<Attr>> {
        op.operands().map(|value| op.body.constant(cx, value)).collect()
    };
    let flow = op.region_branch(cx)?;
    let mut way = Vec::new();
    let mut nexts = (flow.entry)(cx, op, &known(op));
    loop {
        let [next] = nexts[..] else { return None };
        if way.contains(&next) {
            return None;
        }
        way.push(next);
        let Next::Region(number) = next else { return Some(way) };
        let block = op.body.single_block(op.regions()[number])?;
        let end = op.body.op(op.body.last_op(block)?);
        nexts = match end.region_end(cx)?.next {
            Some(find) => find(cx, end, &known(end)),
            None => (flow.onward)(cx, op, number),
        };
    }
}

/// All values that begin where control goes: arguments or results.
fn begun(op: OpRef<'_>, next: Next) -> Vec<ValueId> {
    match next {
        Next::Region(number) => op.entry_args(number).to_vec(),
        Next::After => op.results().collect(),
    }
}

fn inline(rw: &mut Rewriter<'_>, op: OpId, other: Option<fn(OpRef<'_>) -> ValueId>) -> Option<()> {
    let this = rw.op(op);
    if !this.def(rw.cx)?.has(Trait::RecursiveMemoryEffects) {
        return None;
    }
    let steps = steps(rw.cx, this)?;
    let gets_all = |step: &Step| begun(this, step.next).len() == step.inputs.len();
    let other = other.map(|other| other(this));
    if other.is_none() && !steps.iter().all(gets_all) {
        return None;
    }
    let operands = this.region_branch(rw.cx)?.operands;
    let mut given: Vec<_> = this.operands_in(operands(rw.cx, this, steps[0].next)).collect();
    for (at, step) in steps.iter().enumerate() {
        let values = step.values(rw.op(op), &given, other);
        match step.next {
            Next::Region(number) => {
                given = inline_region(rw, op, number, &values, steps[at + 1].next);
            }
            Next::After => rw.replace(op, &values),
        }
    }
    Some(())
}

/// A place where control goes, with the inputs that get their values there.
struct Step {
    next: Next,
    inputs: Vec<ValueId>,
}

impl Step {
    /// What each value that begins here is, when the inputs get what is given.
    fn values(&self, op: OpRef<'_>, given: &[ValueId], other: Option<ValueId>) -> Vec<ValueId> {
        let value = |value: ValueId| match self.inputs.iter().position(|&input| input == value) {
            Some(number) => given[number],
            None => other.expect("a value for what is no input"),
        };
        begun(op, self.next).into_iter().map(value).collect()
    }
}

/// The only way that control can take. The last step leaves the operation.
fn steps(cx: &Context, op: OpRef<'_>) -> Option<Vec<Step>> {
    let inputs = op.region_branch(cx)?.inputs;
    let step = |next| Step { next, inputs: inputs(cx, op, next) };
    Some(only_way(cx, op)?.into_iter().map(step).collect())
}

/// Puts a region before its operation, and gives the values that go on to where control goes next.
fn inline_region(
    rw: &mut Rewriter<'_>,
    op: OpId,
    number: usize,
    values: &[ValueId],
    next: Next,
) -> Vec<ValueId> {
    let block = rw.body.entry(rw.body.regions(op)[number]).expect("a region that control enters");
    let end = rw.body.last_op(block).expect("an operation that ends the region");
    rw.inline_block(block, Place::Before(op), values);
    let this = rw.op(end);
    let range = this.region_end(rw.cx).map_or(0..0, |rule| (rule.operands)(rw.cx, this, next));
    let given = this.operands_in(range).collect();
    rw.erase(end);
    given
}
