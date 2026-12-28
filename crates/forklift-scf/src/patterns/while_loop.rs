//! Simpler `scf.while`.

use forklift_arith::{CmpIOp, ConstantOp, make};
use forklift_ir::body::{BlockId, Body, OpId, OpRef, Place, RegionId, ValueId};
use forklift_ir::context::Context;
use forklift_ir::data::{Attr, Type};
use forklift_ir::rewrite::Rewriter;

use super::{Rule, end_of, only_ends, take, yielded};
use crate::{ConditionOp, IfOp, WhileOp};

pub const RULES: [(&str, Rule); 4] = [
    ("WhileConditionTruth", condition_is_true_after),
    ("WhileCmpCond", comparison_is_known_after),
    ("WhileOpAlignBeforeArgs", pass_in_order),
    ("WhileMoveIfDown", move_if_after),
];

/// The parts of a loop.
struct Parts {
    /// The region before the condition, and the one after it.
    regions: [RegionId; 2],
    /// The first block of the region after the condition.
    after: BlockId,
    /// The `scf.condition`.
    end: OpId,
    condition: ValueId,
    /// What goes on to the region after the condition and to the results.
    passed: Vec<ValueId>,
}

fn parts(cx: &Context, body: &Body, op: OpId) -> Option<Parts> {
    let regions = [body.regions(op)[0], body.regions(op)[1]];
    let end = end_of(body, regions[0])?;
    let view = ConditionOp::view(cx, body.op(end))?;
    let (condition, passed) = (view.condition(), view.args().collect());
    Some(Parts { regions, after: body.entry(regions[1])?, end, condition, passed })
}

/// What is passed on, with the argument that it becomes in the region after the condition.
fn pairs(body: &Body, parts: &Parts) -> Vec<(ValueId, ValueId)> {
    parts.passed.iter().copied().zip(body.args(parts.after).iter().copied()).collect()
}

/// Control comes to the region after the condition only if that is true.
fn condition_is_true_after(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let parts = parts(rw.cx, rw.body, op)?;
    let mut truth = None;
    for (passed, arg) in pairs(rw.body, &parts) {
        if passed == parts.condition && !rw.body.is_unused(arg) {
            let truth = *truth.get_or_insert_with(|| make::number(rw, op, Type::I1, 1));
            rw.replace_uses(arg, truth);
        }
    }
    truth.map(|_| ())
}

/// So the same comparison is true there again, and the opposite one false.
fn comparison_is_known_after(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let parts = parts(rw.cx, rw.body, op)?;
    let compare = CmpIOp::view(rw.cx, rw.op(rw.body.maker(parts.condition)?))?.0.id;
    let mut changed = false;
    for pair in pairs(rw.body, &parts) {
        for side in 0..2 {
            changed |= use_comparison(rw, compare, side, pair);
        }
    }
    changed.then_some(())
}

/// If a true comparison has the passed value on a side, replaces those of the argument that say the
/// same or the opposite.
fn use_comparison(
    rw: &mut Rewriter<'_>,
    compare: OpId,
    side: usize,
    (passed, arg): (ValueId, ValueId),
) -> bool {
    if rw.body.operand(compare, side) != passed {
        return false;
    }
    let mut changed = false;
    for user in rw.body.uses(arg).map(|(user, _)| user).collect::<Vec<_>>() {
        let Some(holds) = same_or_opposite(rw, compare, user, 1 - side) else { continue };
        let known = if holds { Attr::TRUE } else { Attr::FALSE };
        rw.replace_with(user, ConstantOp::make(rw.cx, rw.body.loc(user), Type::I1, known));
        changed = true;
    }
    changed
}

/// Whether a comparison says the same as another one that has the same operand on one side, or the
/// opposite. `None` if it is something else, or is gone already.
fn same_or_opposite(rw: &Rewriter<'_>, one: OpId, other: OpId, side: usize) -> Option<bool> {
    if !rw.body.is_alive(other) {
        return None;
    }
    let [one, other] = [one, other].map(|op| CmpIOp::view(rw.cx, rw.op(op)));
    let (one, other) = (one?, other?);
    let [first, second] = [one, other].map(|compare| compare.predicate(rw.cx));
    if one.0.operand(side) != other.0.operand(side) {
        return None;
    }
    let is_same = first == second;
    (is_same || second == Some(first?.inverted())).then_some(is_same)
}

/// If all arguments of the first region are passed on, each once, passes them on in their order.
fn pass_in_order(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let parts = parts(rw.cx, rw.body, op)?;
    let args = rw.body.args(rw.body.entry(parts.regions[0])?).to_vec();
    let places = places_out_of_order(&parts.passed, &args)?;
    let operands = [&[parts.condition], &args[..]].concat();
    rw.modify(parts.end, |body| body.set_operands(parts.end, &operands));
    let types: Vec<_> = args.iter().map(|&arg| rw.body.type_of(arg)).collect();
    let new = remake(rw, op, &types);
    let with_loc: Vec<_> = types.into_iter().map(|ty| (ty, rw.body.loc(op))).collect();
    let after = rw.new_block(parts.regions[1], Some(parts.after), &with_loc);
    let new_args: Vec<_> = places.iter().map(|&at| rw.body.args(after)[at]).collect();
    rw.inline_block(parts.after, Place::End(after), &new_args);
    let results: Vec<_> = places.iter().map(|&at| rw.body.result(new, at)).collect();
    rw.replace(op, &results);
    Some(())
}

/// Where each passed value is among the arguments, if they are the same ones in another order.
fn places_out_of_order(passed: &[ValueId], args: &[ValueId]) -> Option<Vec<usize>> {
    let place = |value: &ValueId| args.iter().position(|arg| arg == value);
    let places: Vec<_> = passed.iter().map(place).collect::<Option<_>>()?;
    let mut sorted = places.clone();
    sorted.sort_unstable();
    let is_each_once = sorted.iter().copied().eq(0..args.len());
    (is_each_once && sorted != places).then_some(places)
}

/// Makes a loop with the regions and operands of another one, and with other results.
fn remake(rw: &mut Rewriter<'_>, op: OpId, results: &[Type]) -> OpId {
    let inits: Vec<_> = rw.body.operands(op).collect();
    let [before, after] = [rw.body.regions(op)[0], rw.body.regions(op)[1]];
    let regions = [before, after].map(|region| take(rw, region));
    rw.set_place(Place::Before(op));
    rw.insert(WhileOp::make(rw.cx, rw.body.loc(op), &inits, results, regions[0], regions[1]))
}

/// Moves a `scf.if` with the condition of the loop from right before the condition to the start of
/// the region after it, where control comes only if the condition is true.
fn move_if_after(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let parts = parts(rw.cx, rw.body, op)?;
    let inner = rw.body.previous(parts.end)?;
    let view = IfOp::view(rw.cx, rw.op(inner))?;
    let ways = [view.then_region(), view.else_region()];
    if view.condition() != parts.condition || !only_ends(rw.body, ways[1]) {
        return None;
    }
    use_either_side(rw, &parts, inner, ways);
    let needed = used_from(rw.body, ways[0], parts.regions[0]);
    let mut types: Vec<_> = rw.op(op).result_types().collect();
    types.extend(needed.iter().map(|&value| rw.body.type_of(value)));
    let new = remake(rw, op, &types);
    pass_more(rw, &parts, &needed, ways[0]);
    inline_at_start(rw, ways[0], parts.after)?;
    rw.erase(inner);
    let results: Vec<_> = rw.body.results(new).take(rw.body.result_count(op)).collect();
    rw.replace(op, &results);
    Some(())
}

/// Moves what a region does, without the operation that ends it, to the start of a block.
fn inline_at_start(rw: &mut Rewriter<'_>, region: RegionId, to: BlockId) -> Option<()> {
    let (block, end) = (rw.body.entry(region)?, end_of(rw.body, region)?);
    rw.erase(end);
    rw.inline_block(block, Place::Start(to), &[]);
    Some(())
}

/// What the `scf.if` gives is known on both sides of the condition: if that is false, the loop ends
/// with one value, and if it is true, the region after it goes on with the other.
fn use_either_side(rw: &mut Rewriter<'_>, parts: &Parts, inner: OpId, ways: [RegionId; 2]) {
    let [yes, no] = ways.map(|way| yielded(rw.body, way));
    for (passed, arg) in pairs(rw.body, parts) {
        if rw.body.maker(passed) == Some(inner) {
            let number = rw.body.index(passed);
            rw.replace_uses(passed, no[number]);
            rw.replace_uses(arg, yes[number]);
        }
    }
}

/// Passes more values on to the region after the condition, and uses them inside a region.
fn pass_more(rw: &mut Rewriter<'_>, parts: &Parts, values: &[ValueId], inside: RegionId) {
    let operands: Vec<_> = rw.body.operands(parts.end).chain(values.iter().copied()).collect();
    rw.modify(parts.end, |body| body.set_operands(parts.end, &operands));
    let loc = rw.body.loc(parts.end);
    for &value in values {
        let arg = rw.body.add_arg(parts.after, rw.body.type_of(value), loc);
        rw.replace_uses_if(value, arg, |body, user| body.is_in(user, inside));
    }
}

/// The values from directly inside one region that are used in another, each once, in the order in
/// which operations with others inside come after those.
fn used_from(body: &Body, region: RegionId, from: RegionId) -> Vec<ValueId> {
    fn visit(op: OpRef<'_>, from: RegionId, found: &mut Vec<ValueId>) {
        for &region in op.regions() {
            all_in(op.body, region, from, found);
        }
        for value in op.operands() {
            let region = op.body.home(value).and_then(|block| op.body.region_of(block));
            if region == Some(from) && !found.contains(&value) {
                found.push(value);
            }
        }
    }
    fn all_in(body: &Body, region: RegionId, from: RegionId, found: &mut Vec<ValueId>) {
        let ops = body.region_blocks(region).flat_map(|block| body.block_ops(block));
        ops.for_each(|op| visit(body.op(op), from, found));
    }
    let mut found = Vec::new();
    all_in(body, region, from, &mut found);
    found
}
