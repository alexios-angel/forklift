//! Erases operations that nobody needs: nothing uses their results, and they do nothing else.
//!
//! What it does follows `eliminateTriviallyDeadOps` in `mlir/lib/Transforms/Utils/RegionUtils.cpp`
//! of LLVM 23.1.4. Unlike [`regions::remove_dead`](crate::regions::remove_dead) it keeps operations
//! that only need each other.

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, RegionId};

/// Erases them from a region, and if asked from those inside it. Tells how many went.
pub fn erase_dead(cx: &Context, body: &mut Body, region: RegionId, deep: bool) -> usize {
    let mut count = 0;
    let blocks: Vec<_> = body.region_blocks(region).collect();
    for block in blocks.into_iter().rev() {
        count += from_the_end(cx, body, block, deep);
    }
    // What is left had a user when it was its turn, for example in a block before its own.
    let mut open: Vec<_> = body.region_ops(region).filter(|&op| body.is_dead(cx, op)).collect();
    while let Some(op) = open.pop() {
        // One that two others needed is in the list twice.
        if body.is_alive(op) {
            open.extend(erase(cx, body, region, op));
            count += 1;
        }
    }
    count
}

/// Erases an operation, and gives those that only it needed.
fn erase(cx: &Context, body: &mut Body, region: RegionId, op: OpId) -> Vec<OpId> {
    let needed = body.values_used(op);
    body.erase(op);
    let makers = needed.into_iter().filter_map(|value| body.maker(value));
    let is_here = |maker| body.block_of(maker).and_then(|at| body.region_of(at)) == Some(region);
    makers
        .filter(|&maker| body.is_alive(maker) && is_here(maker) && body.is_dead(cx, maker))
        .collect()
}

fn from_the_end(cx: &Context, body: &mut Body, block: BlockId, deep: bool) -> usize {
    let mut count = 0;
    let mut next = body.last_op(block);
    while let Some(op) = next {
        next = body.previous(op);
        if body.is_dead(cx, op) {
            body.erase(op);
            count += 1;
        } else if deep && body.child(op).is_none() {
            let regions = body.regions(op).to_vec();
            count += regions.into_iter().map(|r| erase_dead(cx, body, r, deep)).sum::<usize>();
        }
    }
    count
}
