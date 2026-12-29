//! Tells whether operations do the same: they have the same name, attributes and types, and use the
//! same values. Where they came from doesn't matter.
//!
//! The rules follow `OperationEquivalence` in `mlir/lib/IR/OperationSupport.cpp` of LLVM 23.1.4.

use std::hash::{Hash as _, Hasher as _};

use rustc_hash::{FxHashMap, FxHasher};
use smallvec::SmallVec;

use crate::body::{BlockId, Body, OpId, OpRef, RegionId, ValueId};
use crate::context::Context;
use crate::dialect::Trait;

/// Whether two operations differ at most in their operands, places and what is in them.
#[must_use]
pub fn is_same_kind(a: OpRef<'_>, b: OpRef<'_>) -> bool {
    let parts = |op: OpRef<'_>| {
        let (body, id) = (op.body, op.id);
        let counts = (body.operand_count(id), op.successors().len(), op.regions().len());
        (op.name(), body.attrs(id), body.properties(id), counts)
    };
    parts(a) == parts(b) && a.result_types().eq(b.result_types())
}

/// A number that is the same for operations of a body that do the same.
#[must_use]
pub fn hash(cx: &Context, body: &Body, op: OpId) -> u64 {
    let mut hasher = FxHasher::default();
    (body.name(op), body.attrs(op), body.properties(op)).hash(&mut hasher);
    body.results(op).for_each(|value| body.type_of(value).hash(&mut hasher));
    if is_commutative(cx, body, op) {
        let sum = body.operands(op).map(|value| {
            let mut one = FxHasher::default();
            value.hash(&mut one);
            one.finish()
        });
        sum.fold(0, u64::wrapping_add).hash(&mut hasher);
    } else {
        body.operands(op).for_each(|value| value.hash(&mut hasher));
    }
    hasher.finish()
}

/// Whether two operations of a body do the same.
#[must_use]
pub fn is_equal(cx: &Context, body: &Body, a: OpId, b: OpId) -> bool {
    is_equal_in(cx, body, a, b, Also::default())
}

/// What else has to be the same for operations to count as equal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Also {
    /// Where they came from.
    pub places: bool,
    /// The order of the operands, even if it doesn't matter to the operation.
    pub operand_order: bool,
}

/// Whether two operations of a body do the same, and more about them is the same too.
#[must_use]
pub fn is_equal_in(cx: &Context, body: &Body, a: OpId, b: OpId, also: Also) -> bool {
    let (values, blocks) = Default::default();
    Pairs { cx, body, also, values, blocks }.op(a, b)
}

fn is_commutative(cx: &Context, body: &Body, op: OpId) -> bool {
    cx.op_def(body.name(op)).is_some_and(|def| def.has(Trait::Commutative))
}

/// What inside the first operation stands for what inside the second.
struct Pairs<'a> {
    cx: &'a Context,
    body: &'a Body,
    also: Also,
    values: FxHashMap<ValueId, ValueId>,
    blocks: FxHashMap<BlockId, BlockId>,
}

impl Pairs<'_> {
    fn op(&mut self, a: OpId, b: OpId) -> bool {
        let body = self.body;
        // Those with a body of their own count as different, which is safe, and enough so far.
        let is_alone = body.child(a).is_none() && body.child(b).is_none();
        if !is_alone || !is_same_kind(body.op(a), body.op(b)) || !self.operands(a, b) {
            return false;
        }
        if self.also.places && body.loc(a) != body.loc(b) {
            return false;
        }
        self.values.extend(body.results(a).zip(body.results(b)));
        let mut regions = body.regions(a).iter().zip(body.regions(b));
        regions.all(|(&a, &b)| self.region(a, b))
    }
    fn operands(&self, a: OpId, b: OpId) -> bool {
        let body = self.body;
        let is_same = |(a, b): (ValueId, ValueId)| {
            a == b || (body.type_of(a) == body.type_of(b) && self.values.get(&a) == Some(&b))
        };
        if body.operands(a).zip(body.operands(b)).all(is_same) {
            return true;
        }
        let may_be_sorted = !self.also.operand_order && is_commutative(self.cx, body, a);
        may_be_sorted && self.sorted(a) == self.sorted(b)
    }
    fn sorted(&self, op: OpId) -> SmallVec<[ValueId; 4]> {
        let stands_for = |value| self.values.get(&value).copied().unwrap_or(value);
        let mut all: SmallVec<_> = self.body.operands(op).map(stands_for).collect();
        all.sort_unstable();
        all
    }
    fn region(&mut self, a: RegionId, b: RegionId) -> bool {
        let body = self.body;
        let count = |region| body.region_blocks(region).count();
        count(a) == count(b)
            && body.region_blocks(a).zip(body.region_blocks(b)).all(|(a, b)| self.block(a, b))
    }
    fn block(&mut self, a: BlockId, b: BlockId) -> bool {
        let body = self.body;
        let types = |block| body.args(block).iter().map(|&arg| body.type_of(arg));
        let count = |block| body.block_ops(block).count();
        if !self.stands_for(a, b) || !types(a).eq(types(b)) || count(a) != count(b) {
            return false;
        }
        let locs = |block| (0..body.args(block).len()).map(move |at| body.arg_loc(block, at));
        if self.also.places && !locs(a).eq(locs(b)) {
            return false;
        }
        self.values.extend(body.args(a).iter().copied().zip(body.args(b).iter().copied()));
        body.block_ops(a).zip(body.block_ops(b)).all(|(a, b)| {
            let mut next = body.successors(a).iter().zip(body.successors(b));
            self.op(a, b) && next.all(|(&a, &b)| self.stands_for(a, b))
        })
    }
    /// Notes that a block stands for another. It can't stand for two.
    fn stands_for(&mut self, a: BlockId, b: BlockId) -> bool {
        *self.blocks.entry(a).or_insert(b) == b
    }
}
