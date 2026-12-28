//! Simpler `scf.parallel` and `scf.forall`.

use forklift_arith::make;
use forklift_ir::body::{BlockId, OpId, OpRef, Place, RegionId, ValueId};
use forklift_ir::context::Context;
use forklift_ir::data::{Attr, DYNAMIC, Type};
use forklift_ir::rewrite::{Folded, Rewriter};

use super::{Rule, end_of, take};
use crate::flow::{rank, trip_count};
use crate::{ForallOp, InParallelOp, ParallelOp, ReduceOp};

pub const RULES: [(&str, Rule); 2] = [
    ("ParallelOpSingleOrZeroIterationDimsFolder", drop_single_rounds),
    ("MergeNestedParallelLoops", join_with_inner),
];

pub const FORALL_RULES: [(&str, Rule); 4] = [
    ("ForallOpControlOperandsFolder", use_known_bounds),
    ("ForallOpIterArgsFolder", drop_outputs),
    ("ForallOpSingleOrZeroIterationDimsFolder", drop_single_threads),
    ("ForallOpReplaceConstantInductionVar", use_only_number),
];

/// Where each loop of an operation starts and ends, and its steps.
type Bounds = [Vec<Folded>; 3];

/// How many rounds each loop makes, as far as it is known.
fn rounds(rw: &Rewriter<'_>, bounds: &Bounds) -> Vec<Option<u64>> {
    let [from, to, step] = bounds;
    let each = from.iter().zip(to).zip(step);
    let count = |((&from, &to), &step)| trip_count(rw.cx, rw.body, [from, to, step], true);
    // One that is too large for 64 bits is neither 0 nor 1, which is all that matters.
    each.map(|bounds| Some(count(bounds)?.as_u64().unwrap_or(u64::MAX))).collect()
}

fn value_of(rw: &mut Rewriter<'_>, op: OpId, bound: Folded) -> ValueId {
    match bound {
        Folded::Value(value) => value,
        Folded::Attr(attr) => {
            let number = rw.cx.as_i64(attr).expect("a bound is a number");
            make::number(rw, op, Type::INDEX, number)
        }
    }
}

/// Uses where a loop starts for its counter if it makes only one round, and leaves such loops out.
fn drop_counters(rw: &mut Rewriter<'_>, op: OpId, bounds: &mut Bounds, rounds: &[Option<u64>]) {
    let block = rw.body.entry(rw.body.regions(op)[0]).expect("a loop has a body");
    for at in (0..rounds.len()).rev().filter(|&at| rounds[at] == Some(1)) {
        let start = value_of(rw, op, bounds[0][at]);
        let counter = rw.body.args(block)[at];
        rw.replace_uses(counter, start);
        rw.body.erase_arg(block, at);
        for all in bounds.iter_mut() {
            all.remove(at);
        }
    }
}

// ---- parallel -----------------------------------------------------------------------------------

fn parallel_bounds(cx: &Context, op: OpRef<'_>) -> Bounds {
    ["lowerBound", "upperBound", "step"]
        .map(|name| op.operands_in(op.operand_range(cx, name)).map(Folded::Value).collect())
}

/// Makes a `scf.parallel` for an operation, from bounds that are all values.
fn make_parallel(
    rw: &mut Rewriter<'_>,
    op: OpId,
    bounds: &Bounds,
    inits: &[ValueId],
    region: RegionId,
) -> OpId {
    let values = |all: &Vec<Folded>| -> Vec<ValueId> {
        let value =
            |bound: &Folded| if let Folded::Value(value) = bound { Some(*value) } else { None };
        all.iter().filter_map(value).collect()
    };
    let [from, to, step] = bounds.each_ref().map(values);
    let types: Vec<_> = inits.iter().map(|&init| rw.body.type_of(init)).collect();
    let loc = rw.body.loc(op);
    rw.insert(ParallelOp::make(rw.cx, loc, &from, &to, &step, inits, &types, region))
}

fn drop_single_rounds(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let mut bounds = parallel_bounds(rw.cx, rw.op(op));
    let inits: Vec<_> = ParallelOp(rw.op(op)).init_vals(rw.cx).collect();
    let rounds = rounds(rw, &bounds);
    if rounds.contains(&Some(0)) {
        rw.replace(op, &inits);
        return Some(());
    }
    if !rounds.contains(&Some(1)) {
        return None;
    }
    let region = rw.body.regions(op)[0];
    rw.set_place(Place::Before(op));
    drop_counters(rw, op, &mut bounds, &rounds);
    if bounds[0].is_empty() {
        let results = inline_only_round(rw, op, region, &inits)?;
        rw.replace(op, &results);
    } else {
        let region = take(rw, region);
        let new = make_parallel(rw, op, &bounds, &inits, region);
        let results: Vec<_> = rw.body.results(new).collect();
        rw.replace(op, &results);
    }
    Some(())
}

/// Puts the body before the loop, and reduces each first value with the only other one.
fn inline_only_round(
    rw: &mut Rewriter<'_>,
    op: OpId,
    region: RegionId,
    inits: &[ValueId],
) -> Option<Vec<ValueId>> {
    let end = end_of(rw.body, region)?;
    let reduce = ReduceOp::view(rw.cx, rw.op(end))?;
    let blocks: Option<Vec<BlockId>> =
        reduce.reductions().iter().map(|&region| rw.body.entry(region)).collect();
    let blocks = blocks?;
    rw.inline_block(rw.body.entry(region)?, Place::Before(op), &[]);
    let mut results = Vec::new();
    for ((block, &init), operand) in blocks.into_iter().zip(inits).zip(0..) {
        let give = rw.body.last_op(block)?;
        rw.inline_block(block, Place::Before(op), &[init, rw.body.operand(end, operand)]);
        results.push(rw.body.operand(give, 0));
        rw.erase(give);
    }
    rw.erase(end);
    Some(results)
}

/// Joins one with the only one inside, if that doesn't count differently in each round.
fn join_with_inner(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let outer = rw.body.entry(rw.body.regions(op)[0])?;
    let inner = rw.body.first_op(outer)?;
    if rw.body.next(inner) != rw.body.last_op(outer) {
        return None;
    }
    let view = ParallelOp::view(rw.cx, rw.op(inner))?;
    let depends = view.0.operands().any(|value| rw.body.args(outer).contains(&value));
    if depends || view.0.results().len() + rw.body.result_count(op) > 0 {
        return None;
    }
    let region = view.region();
    let [mut bounds, more] = [op, inner].map(|op| parallel_bounds(rw.cx, rw.op(op)));
    bounds.iter_mut().zip(more).for_each(|(all, more)| all.extend(more));
    move_counters(rw, outer, rw.body.entry(region)?);
    let region = take(rw, region);
    rw.set_place(Place::Before(op));
    make_parallel(rw, op, &bounds, &[], region);
    rw.replace(op, &[]);
    Some(())
}

/// Puts the arguments of a block before those of another one.
fn move_counters(rw: &mut Rewriter<'_>, from: BlockId, to: BlockId) {
    for (at, arg) in rw.body.args(from).to_vec().into_iter().enumerate() {
        let loc = rw.body.arg_loc(from, at);
        let new = rw.body.insert_arg(to, at, rw.body.type_of(arg), loc);
        rw.replace_uses(arg, new);
    }
}

// ---- forall -------------------------------------------------------------------------------------

/// The attribute with the numbers of each list of bounds, and the name of its operands.
const BOUNDS: [(&str, &str); 3] = [
    ("staticLowerBound", "dynamicLowerBound"),
    ("staticUpperBound", "dynamicUpperBound"),
    ("staticStep", "dynamicStep"),
];

fn forall_bounds(cx: &Context, op: OpRef<'_>) -> Bounds {
    BOUNDS.map(|(numbers, values)| {
        let mut values = op.operands_in(op.operand_range(cx, values)).map(Folded::Value);
        let bound = |number| match number {
            DYNAMIC => values.next().expect("a value for each number that isn't known"),
            number => Folded::Attr(cx.int(Type::INDEX, number)),
        };
        op.ints(cx, numbers).into_iter().map(bound).collect()
    })
}

/// Gives a `scf.forall` other bounds and outputs.
fn set_operands(rw: &mut Rewriter<'_>, op: OpId, bounds: &Bounds, outputs: &[ValueId]) {
    let cx = rw.cx;
    let mut operands = Vec::new();
    let mut sizes = Vec::new();
    let mut numbers = Vec::new();
    for all in bounds {
        let before = operands.len();
        let number = |bound: &Folded| match *bound {
            Folded::Attr(attr) => cx.as_i64(attr).unwrap_or(DYNAMIC),
            Folded::Value(value) => {
                operands.push(value);
                DYNAMIC
            }
        };
        numbers.push(cx.i64_array(&all.iter().map(number).collect::<Vec<_>>()));
        sizes.push(operands.len() - before);
    }
    sizes.push(outputs.len());
    operands.extend(outputs);
    let sizes: Vec<_> = sizes.iter().map(|&size| i32::try_from(size).unwrap_or(i32::MAX)).collect();
    rw.modify(op, |body| {
        body.set_operands(op, &operands);
        body.set_attr(cx, op, "operandSegmentSizes", cx.i32_array(&sizes));
        BOUNDS.iter().zip(numbers).for_each(|((name, _), all)| body.set_attr(cx, op, name, all));
    });
}

/// Writes bounds that are constants as numbers.
fn use_known_bounds(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let mut bounds = forall_bounds(rw.cx, rw.op(op));
    let mut changed = false;
    for bound in bounds.iter_mut().flatten() {
        let Folded::Value(value) = *bound else { continue };
        let known = rw.body.constant(rw.cx, value);
        // The number that stands for a value can't stand for itself.
        if let Some(known) = known.filter(|&known| rw.cx.as_i64(known) != Some(DYNAMIC)) {
            *bound = Folded::Attr(known);
            changed = true;
        }
    }
    let outputs: Vec<_> = ForallOp(rw.op(op)).outputs(rw.cx).collect();
    changed.then(|| set_operands(rw, op, &bounds, &outputs))
}

/// Drops the outputs that no thread writes to, or whose result nobody uses.
fn drop_outputs(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let outputs: Vec<_> = ForallOp(rw.op(op)).outputs(rw.cx).collect();
    let is_gone = |at| rw.body.is_unused(rw.body.result(op, at)) || writers(rw, op, at).is_empty();
    let (gone, stay): (Vec<_>, Vec<_>) = (0..outputs.len()).partition(|&at| is_gone(at));
    if gone.is_empty() {
        return None;
    }
    for &at in gone.iter().rev() {
        drop_output(rw, op, at, outputs[at]);
    }
    let bounds = forall_bounds(rw.cx, rw.op(op));
    let results: Vec<_> = gone.iter().map(|&at| rw.body.result(op, at)).collect();
    let new = rw.remake_without(op, |result| results.contains(&result));
    set_operands(rw, new, &bounds, &stay.iter().map(|&at| outputs[at]).collect::<Vec<_>>());
    Some(())
}

/// The place of the argument for an output.
fn output_arg(rw: &Rewriter<'_>, op: OpId, at: usize) -> usize {
    rank(rw.cx, rw.op(op)) + at
}

/// The operations at the end of a `scf.forall` that write to an output.
fn writers(rw: &Rewriter<'_>, op: OpId, at: usize) -> Vec<OpId> {
    let output = rw.op(op).entry_args(0)[output_arg(rw, op, at)];
    let end = end_of(rw.body, rw.body.regions(op)[0]);
    let users = rw.body.uses(output).map(|(user, _)| user);
    users.filter(|&user| rw.body.parent(user) == end).collect()
}

/// Uses what is passed for an output instead of its argument and of its result.
fn drop_output(rw: &mut Rewriter<'_>, op: OpId, at: usize, passed: ValueId) {
    for writer in writers(rw, op, at) {
        // One that names the output twice is in the list twice.
        if rw.body.is_alive(writer) {
            rw.erase(writer);
        }
    }
    let place = output_arg(rw, op, at);
    let arg = rw.op(op).entry_args(0)[place];
    rw.replace_uses(arg, passed);
    rw.replace_uses(rw.body.result(op, at), passed);
    if let Some(block) = rw.body.entry(rw.body.regions(op)[0]) {
        rw.modify(op, |body| body.erase_arg(block, place));
    }
}

/// How many threads each loop starts. MLIR doesn't say if one bound is a number and the other isn't.
fn threads(rw: &Rewriter<'_>, bounds: &Bounds) -> Vec<Option<u64>> {
    let is_number = |bound: &Folded| matches!(bound, Folded::Attr(_));
    let alike = |at: usize| is_number(&bounds[0][at]) == is_number(&bounds[1][at]);
    let rounds = rounds(rw, bounds).into_iter().enumerate();
    rounds.map(|(at, rounds)| rounds.filter(|_| alike(at))).collect()
}

/// Drops the loops that start one thread, unless it is said on which device each thread runs.
fn drop_single_threads(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let cx = rw.cx;
    let has_devices = |mapping: Attr| cx.as_array(mapping).is_none_or(|all| !all.is_empty());
    if ForallOp(rw.op(op)).mapping(cx).is_some_and(has_devices) {
        return None;
    }
    let mut bounds = forall_bounds(cx, rw.op(op));
    let outputs: Vec<_> = ForallOp(rw.op(op)).outputs(cx).collect();
    let threads = threads(rw, &bounds);
    if threads.contains(&Some(0)) {
        rw.replace(op, &outputs);
        return Some(());
    }
    let is_single = threads.iter().all(|&threads| threads == Some(1));
    // What a single thread writes would have to become operations on tensors.
    if !threads.contains(&Some(1)) || is_single && !outputs.is_empty() {
        return None;
    }
    let region = rw.body.regions(op)[0];
    let end =
        end_of(rw.body, region).filter(|&end| InParallelOp::view(cx, rw.op(end)).is_some())?;
    rw.set_place(Place::Before(op));
    drop_counters(rw, op, &mut bounds, &threads);
    if is_single {
        rw.inline_block(rw.body.entry(region)?, Place::Before(op), &[]);
        rw.erase(end);
        rw.replace(op, &[]);
    } else {
        set_operands(rw, op, &bounds, &outputs);
    }
    Some(())
}

/// Uses where a loop starts for its counter if it starts only one thread.
fn use_only_number(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let bounds = forall_bounds(rw.cx, rw.op(op));
    let mut changed = false;
    for (at, threads) in threads(rw, &bounds).into_iter().enumerate() {
        let counter = rw.op(op).entry_args(0)[at];
        if threads == Some(1) && !rw.body.is_unused(counter) {
            let start = value_of(rw, op, bounds[0][at]);
            rw.replace_uses(counter, start);
            changed = true;
        }
    }
    changed.then_some(())
}
