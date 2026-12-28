//! Simpler `scf.if`.

use forklift_arith::{AndIOp, XOrIOp, make};
use forklift_ir::body::{BlockId, Body, OpId, Place, RegionId, ValueId};
use forklift_ir::context::Context;
use forklift_ir::data::{Attr, Type};
use forklift_ir::rewrite::{Folding, Outcome, Rewriter};

use super::{Rule, end_of, only_ends, take, yielded};
use crate::{IfOp, YieldOp};

pub const RULES: [(&str, Rule); 6] = [
    ("CombineIfs", join_with_previous),
    ("CombineNestedIfs", join_with_inner),
    ("ConditionPropagation", condition_is_known_inside),
    ("ConvertTrivialIfToSelect", choose_from_outside),
    ("RemoveEmptyElseBranch", erase_empty_else),
    ("ReplaceIfYieldWithConditionOrValue", use_condition),
];

/// `if (!c) A else B` is `if (c) B else A`.
pub fn swap_if_inverted(this: &mut Folding<'_>) -> Option<Outcome> {
    let [yes, no] = ways(this.body, this.op);
    let first = this.body.entry(yes)?;
    this.body.entry(no)?;
    let condition = make::inverse_of(this.cx, this.body, this.operand(0))?;
    this.body.set_operand(this.op, 0, condition);
    this.body.detach_block(first);
    this.body.move_blocks(no, yes, None);
    this.body.put_block(first, no, None);
    Some(Outcome::Changed)
}

/// The region for a condition that is true, and the one for one that is false.
fn ways(body: &Body, op: OpId) -> [RegionId; 2] {
    [body.regions(op)[0], body.regions(op)[1]]
}

fn is_if(cx: &Context, body: &Body, op: OpId) -> bool {
    IfOp::view(cx, body.op(op)).is_some()
}

// ---- Two in one ---------------------------------------------------------------------------------

/// Joins one with the one right before it, if they have the same condition or opposite ones.
fn join_with_previous(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let before = rw.body.previous(op).filter(|&before| is_if(rw.cx, rw.body, before))?;
    let [condition, other] = [before, op].map(|op| rw.body.operand(op, 0));
    let mut then = ways(rw.body, op);
    if are_opposite(rw, condition, other) {
        then.reverse();
    } else if condition != other {
        return None;
    }
    let mut types: Vec<_> = rw.op(before).result_types().collect();
    let split = types.len();
    types.extend(rw.op(op).result_types());
    let [yes, no] = join_ways(rw, before, then);
    rw.set_place(Place::Before(op));
    let joined = rw.insert(IfOp::make(rw.cx, rw.body.loc(op), condition, &types, yes, no));
    let results: Vec<_> = rw.body.results(joined).collect();
    rw.replace(before, &results[..split]);
    rw.replace(op, &results[split..]);
    Some(())
}

fn are_opposite(rw: &Rewriter<'_>, one: ValueId, other: ValueId) -> bool {
    let is_inverse = |a, b| make::inverse_of(rw.cx, rw.body, a) == Some(b);
    is_inverse(one, other) || is_inverse(other, one)
}

/// Takes the regions of an operation, each followed by the one that then runs in the next one.
fn join_ways(rw: &mut Rewriter<'_>, before: OpId, then: [RegionId; 2]) -> [RegionId; 2] {
    let ways = ways(rw.body, before);
    for (way, then) in ways.into_iter().zip(then) {
        use_yielded_in(rw, before, way, then);
    }
    [0, 1].map(|way| join_regions(rw, ways[way], then[way]))
}

/// Uses what a region gives for the results of its operation, inside another region.
fn use_yielded_in(rw: &mut Rewriter<'_>, op: OpId, region: RegionId, inside: RegionId) {
    let given = yielded(rw.body, region);
    for (result, value) in rw.body.results(op).zip(given) {
        rw.replace_uses_if(result, value, |body, user| body.is_in(user, inside));
    }
}

/// Takes the regions of two operations as one that does first the one and then the other.
fn join_regions(rw: &mut Rewriter<'_>, first: RegionId, second: RegionId) -> RegionId {
    match [first, second].map(|region| rw.body.entry(region)) {
        [None, Some(_)] => return take(rw, second),
        [Some(to), Some(from)] => join_blocks(rw, to, from),
        _ => {}
    }
    take(rw, first)
}

/// Moves what is in a block behind what is in another. Both end with `scf.yield`, and then one gives
/// the values of both.
fn join_blocks(rw: &mut Rewriter<'_>, to: BlockId, from: BlockId) {
    let ends = [to, from].map(|block| rw.body.last_op(block).expect("a scf.yield"));
    rw.inline_block(from, Place::End(to), &[]);
    let values: Vec<_> = ends.iter().flat_map(|&end| rw.body.operands(end)).collect();
    rw.set_place(Place::End(to));
    rw.insert(YieldOp::make(rw.cx, rw.body.loc(ends[1]), &values));
    ends.into_iter().for_each(|end| rw.erase(end));
}

/// The `scf.if` that is all there is in another one.
fn only_inner(rw: &Rewriter<'_>, op: OpId) -> Option<OpId> {
    let [yes, no] = ways(rw.body, op);
    let inner = rw.body.first_op(rw.body.last_block(yes)?)?;
    let is_only = rw.body.next(inner).is_some_and(|next| end_of(rw.body, yes) == Some(next));
    if !is_only || !is_if(rw.cx, rw.body, inner) {
        return None;
    }
    let is_plain = |region| only_ends(rw.body, region);
    (is_plain(no) && is_plain(ways(rw.body, inner)[1])).then_some(inner)
}

/// What `scf.if` gives after it is joined with the one inside.
struct Joined {
    /// What its region gives if both conditions are true.
    yes: Vec<ValueId>,
    /// What it gives if one is false.
    no: Vec<ValueId>,
    /// The results that only the outer condition decides about.
    by_outer: Vec<usize>,
}

fn joined(rw: &Rewriter<'_>, op: OpId, inner: OpId) -> Option<Joined> {
    let [outer_yes, no] = ways(rw.body, op).map(|region| yielded(rw.body, region));
    let [inner_yes, inner_no] = ways(rw.body, inner).map(|region| yielded(rw.body, region));
    let mut joined = Joined { yes: outer_yes, no, by_outer: Vec::new() };
    for (at, value) in joined.yes.iter_mut().enumerate() {
        if rw.body.maker(*value) != Some(inner) {
            joined.by_outer.push(at);
            continue;
        }
        // Whichever condition is false, the result has to be the same.
        let number = rw.body.index(*value);
        if inner_no[number] != joined.no[at] {
            return None;
        }
        *value = inner_yes[number];
    }
    Some(joined)
}

/// Joins one with the only one inside, whose condition then has to be true too.
fn join_with_inner(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let inner = only_inner(rw, op)?;
    let joined = joined(rw, op, inner)?;
    let end = end_of(rw.body, ways(rw.body, inner)[0])?;
    rw.modify(end, |body| body.set_operands(end, &joined.yes));
    let new = make_joined(rw, op, inner, &joined.no);
    let mut results: Vec<_> = rw.body.results(new).collect();
    let condition = rw.body.operand(op, 0);
    rw.set_place(Place::Before(new));
    for at in joined.by_outer {
        results[at] = make::choose(rw, op, condition, joined.yes[at], joined.no[at]);
    }
    rw.replace(op, &results);
    Some(())
}

/// Makes a `scf.if` that does what the inner one does if both conditions are true, and that gives
/// some values if not.
fn make_joined(rw: &mut Rewriter<'_>, op: OpId, inner: OpId, no: &[ValueId]) -> OpId {
    let loc = rw.body.loc(op);
    let [outer, own] = [op, inner].map(|op| rw.body.operand(op, 0));
    rw.set_place(Place::Before(op));
    let both = rw.insert(AndIOp::make(rw.cx, loc, outer, own, Type::I1));
    let both = rw.body.result(both, 0);
    let region = ways(rw.body, inner)[0];
    let regions = [take(rw, region), rw.body.new_region()];
    let types: Vec<_> = rw.op(op).result_types().collect();
    let new = rw.insert(IfOp::make(rw.cx, loc, both, &types, regions[0], regions[1]));
    if !no.is_empty() {
        rw.new_block(regions[1], None, &[]);
        rw.insert(YieldOp::make(rw.cx, loc, no));
    }
    new
}

// ---- What is known ------------------------------------------------------------------------------

/// Uses `true` and `false` for the condition inside the regions.
fn condition_is_known_inside(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let condition = rw.body.operand(op, 0);
    if rw.body.constant(rw.cx, condition).is_some() {
        return None;
    }
    let ways = ways(rw.body, op);
    let mut known = [None, None];
    for (user, at) in rw.body.uses(condition).collect::<Vec<_>>() {
        let Some(way) = ways.iter().position(|&way| rw.body.is_in(user, way)) else { continue };
        let is_true = i64::from(way == 0);
        let value = *known[way].get_or_insert_with(|| make::number(rw, op, Type::I1, is_true));
        rw.modify(user, |body| body.set_operand(user, at, value));
    }
    known.iter().any(Option::is_some).then_some(())
}

/// Chooses between values from outside with `arith.select`.
fn choose_from_outside(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let ways = ways(rw.body, op);
    let [yes, no] = ways.map(|way| yielded(rw.body, way));
    let is_from = |value, way: usize| {
        rw.body.home(value).and_then(|block| rw.body.region_of(block)) == Some(ways[way])
    };
    let stays = |(&yes, &no): (&ValueId, &ValueId)| is_from(yes, 0) || is_from(no, 1);
    let stays: Vec<_> = yes.iter().zip(&no).map(stays).collect();
    if stays.iter().all(|&stays| stays) {
        return None;
    }
    let condition = rw.body.operand(op, 0);
    let new = keep_some_results(rw, op, &stays);
    rw.set_place(Place::Before(new));
    let mut left = rw.body.results(new);
    let result = |at| match stays[at] {
        true => left.next().expect("a result for each that stays"),
        false => make::choose(rw, op, condition, yes[at], no[at]),
    };
    let results: Vec<_> = (0..stays.len()).map(result).collect();
    rw.replace(op, &results);
    Some(())
}

/// Makes a `scf.if` with the regions of another one, and with only some of its results.
fn keep_some_results(rw: &mut Rewriter<'_>, op: OpId, stays: &[bool]) -> OpId {
    let kept = |all: Vec<ValueId>| -> Vec<_> {
        all.into_iter().zip(stays).filter(|&(_, &stays)| stays).map(|(value, _)| value).collect()
    };
    let ways = ways(rw.body, op);
    for way in ways {
        let end = end_of(rw.body, way).expect("a scf.yield");
        let values = kept(yielded(rw.body, way));
        rw.modify(end, |body| body.set_operands(end, &values));
    }
    let types = kept(rw.body.results(op).collect());
    let types: Vec<_> = types.into_iter().map(|result| rw.body.type_of(result)).collect();
    let [yes, no] = ways.map(|way| take(rw, way));
    rw.set_place(Place::Before(op));
    let condition = rw.body.operand(op, 0);
    rw.insert(IfOp::make(rw.cx, rw.body.loc(op), condition, &types, yes, no))
}

fn erase_empty_else(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let [_, no] = ways(rw.body, op);
    let block = rw.body.last_block(no)?;
    if rw.body.result_count(op) > 0 || !only_ends(rw.body, no) {
        return None;
    }
    rw.erase_block(block);
    rw.modify(op, |_| ());
    Some(())
}

/// A result that is the same either way is that value. One that is true exactly if the condition is
/// true or false needs no `scf.if`.
fn use_condition(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let [yes, no] = ways(rw.body, op).map(|way| yielded(rw.body, way));
    rw.set_place(Place::Before(op));
    let mut changed = false;
    for (result, (yes, no)) in rw.body.results(op).zip(yes.into_iter().zip(no)) {
        if rw.body.is_unused(result) {
            continue;
        }
        let known = [yes, no].map(|value| rw.body.constant(rw.cx, value));
        let value = match known {
            _ if yes == no => Some(yes),
            [Some(Attr::TRUE), Some(Attr::FALSE)] => Some(rw.body.operand(op, 0)),
            [Some(Attr::FALSE), Some(Attr::TRUE)] => invert_condition(rw, op, yes),
            _ => None,
        };
        if let Some(value) = value {
            rw.replace_uses(result, value);
            changed = true;
        }
    }
    changed.then_some(())
}

/// Makes the inverse of the condition, with a constant like the one that makes a value.
fn invert_condition(rw: &mut Rewriter<'_>, op: OpId, like: ValueId) -> Option<ValueId> {
    let (loc, like) = (rw.body.loc(op), rw.body.maker(like)?);
    let one = rw.constant(like, Attr::TRUE, Type::I1, loc)?;
    let (condition, one) = (rw.body.operand(op, 0), rw.body.result(one, 0));
    let inverse = rw.insert(XOrIOp::make(rw.cx, loc, condition, one, Type::I1));
    Some(rw.body.result(inverse, 0))
}
