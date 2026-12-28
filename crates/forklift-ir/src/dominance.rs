//! Which blocks and operations are always passed on the way to others.
//!
//! The rules for graph regions and for nested operations follow `mlir/lib/IR/Dominance.cpp` of
//! LLVM 23.1.4. The tree is found as in "A Simple, Fast Dominance Algorithm" by Cooper, Harvey and
//! Kennedy.

use rustc_hash::FxHashMap;

use crate::body::{BlockId, Body, OpId, RegionId, Source, ValueId};
use crate::context::Context;
use crate::dialect::Trait;

/// The dominator trees of all regions in one operation, without those of the bodies inside.
pub struct Dominance {
    /// For each block that can be reached, in a region of several: its place in a walk of the tree,
    /// and the number of blocks under it, itself included.
    blocks: FxHashMap<BlockId, (u32, u32)>,
}

impl Dominance {
    /// Finds the trees of all that is inside an operation. They hold until blocks or jumps change.
    #[must_use]
    pub fn new(body: &Body, op: OpId) -> Self {
        let mut found = Self { blocks: FxHashMap::default() };
        let mut regions = body.regions(op).to_vec();
        while let Some(region) = regions.pop() {
            if body.single_block(region).is_none() {
                found.add_region(body, region);
            }
            let ops = body.region_blocks(region).flat_map(|block| body.block_ops(block));
            // The regions of a stub are in another body.
            let ops = ops.filter(|&op| body.child(op).is_none());
            ops.for_each(|op| regions.extend(body.regions(op)));
        }
        found
    }
    fn add_region(&mut self, body: &Body, region: RegionId) {
        let Some(entry) = body.entry(region) else { return };
        let mut order = body.post_order(entry);
        order.reverse();
        let parents = immediate_dominators(body, &order);
        // A dominator comes before all that it dominates, so one pass from the end counts them.
        let mut sizes = vec![1; order.len()];
        for at in (1..order.len()).rev() {
            sizes[parents[at]] += sizes[at];
        }
        let mut next_child = vec![1; order.len()];
        let mut starts = vec![0; order.len()];
        for at in 1..order.len() {
            let parent = parents[at];
            starts[at] = starts[parent] + next_child[parent];
            next_child[parent] += sizes[at];
        }
        self.blocks.extend(order.into_iter().zip(starts.into_iter().zip(sizes)));
    }
    /// The blocks of a region that can be reached, each after the one that dominates it and before
    /// all that this one doesn't. Each comes with the number of blocks that it dominates, itself
    /// included.
    #[must_use]
    pub fn tree(&self, body: &Body, region: RegionId) -> Vec<(BlockId, usize)> {
        let place = |block| self.blocks.get(&block).map_or((0, 1), |&place| place);
        let blocks = body.region_blocks(region).filter(|&block| self.is_reachable(body, block));
        let mut blocks: Vec<_> = blocks.collect();
        blocks.sort_by_key(|&block| place(block).0);
        blocks.into_iter().map(|block| (block, place(block).1 as usize)).collect()
    }
    /// Whether the start of its region leads to the block.
    #[must_use]
    pub fn is_reachable(&self, body: &Body, block: BlockId) -> bool {
        body.previous_block(block).is_none() || self.blocks.contains_key(&block)
    }
    /// Whether each way to block `b` passes `a`, or they are the same. `b` may be deeper.
    #[must_use]
    pub fn block_dominates(&self, body: &Body, a: BlockId, mut b: BlockId) -> bool {
        while body.region_of(a) != body.region_of(b) {
            let Some(outer) = parent_block(body, b) else { return false };
            b = outer;
        }
        self.same_region(a, b)
    }
    fn same_region(&self, a: BlockId, b: BlockId) -> bool {
        if a == b {
            return true;
        }
        // What can't be reached is dominated by everything.
        let Some(&(b, _)) = self.blocks.get(&b) else { return true };
        self.blocks.get(&a).is_some_and(|&(start, size)| (start..start + size).contains(&b))
    }
    /// Whether an operation can use a value.
    #[must_use]
    pub fn value_reaches(&self, cx: &Context, body: &Body, value: ValueId, user: OpId) -> bool {
        let Some(at) = body.block_of(user) else { return false };
        let maker = match body.source(value) {
            Source::Block(block) => return self.block_dominates(body, block, at),
            Source::Op(maker) => maker,
        };
        let Some(home) = body.block_of(maker) else { return false };
        let (mut op, mut block) = (user, at);
        while body.region_of(block) != body.region_of(home) {
            let Some(parent) = body.parent(op) else { return false };
            let Some(outer) = body.block_of(parent) else { return false };
            (op, block) = (parent, outer);
        }
        if block != home {
            return self.same_region(home, block);
        }
        (maker != op && body.is_before(maker, op)) || !in_order(cx, body, home)
    }
}

/// The block around the one that a block is in.
fn parent_block(body: &Body, block: BlockId) -> Option<BlockId> {
    body.block_of(body.owner(body.region_of(block)?)?)
}

/// Whether the operations of a block run one after another. In a graph region they don't, and nobody
/// knows about those of an unknown operation.
#[must_use]
pub fn in_order(cx: &Context, body: &Body, block: BlockId) -> bool {
    let Some(region) = body.region_of(block) else { return true };
    let def = body.owner(region).and_then(|owner| cx.op_def(body.name(owner)));
    body.single_block(region).is_none() || def.is_some_and(|def| !def.has(Trait::GraphRegion))
}

impl Body {
    /// The blocks that a block leads to, itself included. Each comes after those that it leads to,
    /// but for loops.
    #[must_use]
    pub fn post_order(&self, entry: BlockId) -> Vec<BlockId> {
        let mut seen = rustc_hash::FxHashSet::from_iter([entry]);
        let mut order = Vec::new();
        let mut path = vec![(entry, 0)];
        while let Some((block, next)) = path.last_mut() {
            let Some(&successor) = self.block_successors(*block).get(*next) else {
                order.push(*block);
                path.pop();
                continue;
            };
            *next += 1;
            if seen.insert(successor) {
                path.push((successor, 0));
            }
        }
        order
    }
}

/// The nearest block that dominates both. A dominator always has the lower place.
fn common_dominator(parents: &[usize], mut a: usize, mut b: usize) -> usize {
    while a != b {
        if a > b { a = parents[a] } else { b = parents[b] }
    }
    a
}

/// For each block, the place of the nearest one that dominates it. Blocks are in reverse post order.
fn immediate_dominators(body: &Body, order: &[BlockId]) -> Vec<usize> {
    const UNKNOWN: usize = usize::MAX;
    let places: FxHashMap<_, _> = order.iter().copied().zip(0..).collect();
    let mut before = vec![Vec::new(); order.len()];
    for (at, &block) in order.iter().enumerate() {
        for successor in body.block_successors(block) {
            before[places[successor]].push(at);
        }
    }
    let mut parents = vec![UNKNOWN; order.len()];
    parents[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for at in 1..order.len() {
            let known = before[at].iter().copied().filter(|&other| parents[other] != UNKNOWN);
            let parent = known.reduce(|a, b| common_dominator(&parents, a, b));
            let parent = parent.expect("an earlier block leads to each one that can be reached");
            changed |= parents[at] != parent;
            parents[at] = parent;
        }
    }
    parents
}
