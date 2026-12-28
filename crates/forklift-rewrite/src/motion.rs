//! Moves operations to where they do less work, or after those that they need.
//!
//! The rules follow `LoopInvariantCodeMotionUtils.cpp` and `ControlFlowSinkUtils.cpp` in
//! `mlir/lib/Transforms/Utils`, and `mlir/lib/Analysis/TopologicalSortUtils.cpp`, of LLVM 23.1.4.

use std::collections::VecDeque;

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, Place, RegionId, Source, ValueId};
use forklift_ir::dialect::Trait;
use forklift_ir::dominance::Dominance;
use rustc_hash::FxHashSet;

/// Moves operations that do the same in each round of a loop to the place before it. Tells how many.
pub fn hoist(cx: &Context, body: &mut Body, op: OpId) -> usize {
    let is_loop = |body: &Body, op| {
        let def = body.op(op).def(cx);
        def.is_some_and(|def| def.interfaces.looping.is_some()) && body.block_of(op).is_some()
    };
    // From the inside out, so that an operation can leave several loops.
    let loops = regions_inside_first(body, op, is_loop);
    loops.into_iter().map(|(around, region)| hoist_from(cx, body, around, region)).sum()
}

/// The regions of chosen operations in another one, which counts too. Each operation comes after
/// those inside it.
fn regions_inside_first(
    body: &Body,
    op: OpId,
    is_chosen: impl Fn(&Body, OpId) -> bool,
) -> Vec<(OpId, RegionId)> {
    let mut chosen = body.with_inside(op);
    chosen.retain(|&op| is_chosen(body, op));
    let regions = |op| body.regions(op).iter().map(move |&region| (op, region));
    chosen.into_iter().rev().flat_map(regions).collect()
}

fn hoist_from(cx: &Context, body: &mut Body, around: OpId, region: RegionId) -> usize {
    let mut count = 0;
    let mut open: VecDeque<_> = body.region_ops(region).collect();
    while let Some(op) = open.pop_front() {
        if region_of(body, op) != Some(region) || !can_leave(cx, body, around, op) {
            continue;
        }
        body.move_op(op, Place::Before(around));
        count += 1;
        // What uses it may have been waiting for that.
        let users = body.results(op).flat_map(|result| body.uses(result)).map(|(user, _)| user);
        open.extend(users.filter(|&user| region_of(body, user) == Some(region)));
    }
    count
}

/// Whether an operation can be done before the loop around it, even if that never runs.
fn can_leave(cx: &Context, body: &Body, around: OpId, op: OpId) -> bool {
    let this = body.op(op);
    let is_end = this.def(cx).is_some_and(|def| def.has(Trait::Terminator));
    let is_outside = |value| !is_made_in(body, value, around) || is_made_in(body, value, op);
    !is_end
        && this.leaves_memory_alone(cx)
        && this.can_be_early(cx)
        && body.values_used(op).into_iter().all(is_outside)
}

/// Whether a value is made somewhere in the regions of an operation.
fn is_made_in(body: &Body, value: ValueId, op: OpId) -> bool {
    let block = match body.source(value) {
        Source::Op(maker) => body.block_of(maker),
        Source::Block(block) => Some(block),
    };
    let owner = block.and_then(|block| body.owner(body.region_of(block)?));
    owner.is_some_and(|owner| body.encloses(op, owner))
}

/// Moves operations that only one branch needs into it, so that they aren't done for the others.
/// Tells how many.
pub fn sink(cx: &Context, body: &mut Body, op: OpId) -> usize {
    let is_branch = |body: &Body, op| {
        let flow = body.op(op).def(cx).and_then(|def| def.interfaces.region_branch.as_ref());
        flow.is_some_and(|flow| flow.once)
    };
    let dominance = Dominance::new(body, op);
    let regions = regions_inside_first(body, op, is_branch);
    regions.into_iter().map(|(_, region)| sink_into(cx, body, &dominance, region)).sum()
}

fn sink_into(cx: &Context, body: &mut Body, dominance: &Dominance, region: RegionId) -> usize {
    let Some(entry) = body.entry(region) else { return 0 };
    let mut count = 0;
    let mut open: Vec<_> = body.region_ops(region).collect();
    while let Some(op) = open.pop() {
        for value in body.operands(op).collect::<Vec<_>>() {
            let maker = body.maker(value);
            let moved = maker.filter(|&maker| sink_one(cx, body, dominance, maker, entry));
            count += usize::from(moved.is_some());
            open.extend(moved);
        }
    }
    count
}

/// Moves an operation to the start of a region if only this region needs it. Tells whether it did.
fn sink_one(
    cx: &Context,
    body: &mut Body,
    dominance: &Dominance,
    op: OpId,
    entry: BlockId,
) -> bool {
    let can_move = region_of(body, op) != body.region_of(entry)
        && is_needed_only_from(body, dominance, op, entry)
        && body.op(op).leaves_memory_alone(cx);
    if can_move {
        body.move_op(op, Place::Start(entry));
    }
    can_move
}

fn is_needed_only_from(body: &Body, dominance: &Dominance, op: OpId, entry: BlockId) -> bool {
    let mut users = body.results(op).flat_map(|result| body.uses(result)).map(|(user, _)| user);
    users.all(|user| {
        body.block_of(user).is_some_and(|block| dominance.block_dominates(body, entry, block))
    })
}

/// Puts the operations of a block after those that they need, as far as that is possible. The last
/// one stays if it ends the block. Tells whether all could be sorted.
pub fn sort(cx: &Context, body: &mut Body, block: BlockId) -> bool {
    let is_end =
        |op: &OpId| cx.op_def(body.name(*op)).is_some_and(|def| def.has(Trait::Terminator));
    let mut left: Vec<_> = body.block_ops(block).filter(|op| !is_end(op)).collect();
    let mut waiting = FxHashSet::from_iter(left.iter().copied());
    let mut is_sorted = true;
    while !left.is_empty() {
        let count = left.len();
        left = place_ready(body, left, &mut waiting);
        if left.len() == count {
            // They need each other, so one has to come first.
            is_sorted = false;
            waiting.remove(&left.remove(0));
        }
    }
    is_sorted
}

/// Moves each operation that is ready before all that aren't, and gives these.
fn place_ready(body: &mut Body, ops: Vec<OpId>, waiting: &mut FxHashSet<OpId>) -> Vec<OpId> {
    let mut later = Vec::new();
    for op in ops {
        if !is_ready(body, op, waiting) {
            later.push(op);
            continue;
        }
        waiting.remove(&op);
        if let Some(&first) = later.first() {
            body.move_op(op, Place::Before(first));
        }
    }
    later
}

/// Whether nothing that an operation needs is still to be placed.
fn is_ready(body: &Body, op: OpId, waiting: &FxHashSet<OpId>) -> bool {
    body.values_used(op).into_iter().all(|value| {
        let Source::Op(maker) = body.source(value) else { return true };
        let around = std::iter::successors(Some(maker), |&at| body.parent(at));
        around.take_while(|&at| at != op).all(|at| !waiting.contains(&at))
    })
}

fn region_of(body: &Body, op: OpId) -> Option<RegionId> {
    body.region_of(body.block_of(op)?)
}
