//! Folds operations, and keeps each constant once.
//!
//! What it does follows `mlir/lib/Transforms/Utils/FoldUtils.cpp` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, Place, RegionId, ValueId};
use forklift_ir::data::{Attr, Str, Type};
use forklift_ir::dialect::Trait;
use forklift_ir::location::Loc;
use forklift_ir::rewrite::{Folded, Listener, Outcome, Rewriter, fold};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

/// The dialect that a constant was asked of or that made it, its value and its type.
type Key = (Str, Attr, Type);

/// The constants that were seen or made. They stand at the front of the region that they are kept
/// for, so that all in it can use them.
#[derive(Default)]
pub struct Folder {
    known: FxHashMap<RegionId, FxHashMap<Key, OpId>>,
    /// Under which keys each constant is known.
    keys: FxHashMap<OpId, Vec<Key>>,
}

/// The region that the constants for a block are kept for.
///
/// # Panics
/// If the block is in no region with an owner.
#[must_use]
pub fn region_for_constants(cx: &Context, body: &Body, mut block: BlockId) -> RegionId {
    loop {
        let region = body.region_of(block).expect("a block in a region");
        let owner = body.owner(region).expect("a region with an owner");
        let Some(outer) = body.block_of(owner) else { return region };
        // Nobody knows what an operation without a declaration allows.
        let is_closed = cx.op_def(body.name(owner)).is_none_or(|def| {
            let keeps = cx.op_dialect(body.name(owner)).and_then(|dialect| dialect.keeps_constants);
            def.has(Trait::IsolatedFromAbove)
                || keeps.is_some_and(|keeps| keeps(cx, body.op(owner)))
        });
        if is_closed {
            return region;
        }
        block = outer;
    }
}

fn dialect_of(cx: &Context, body: &Body, op: OpId) -> Str {
    let name = cx.op_name(body.name(op));
    cx.str(name.split_once('.').map_or("", |(dialect, _)| dialect))
}

impl Folder {
    fn owns(&self, op: OpId) -> bool {
        self.keys.contains_key(&op)
    }
    /// Notes a constant that is there. If it is known already, the first one is used instead of it,
    /// and it goes. Tells whether it stayed.
    pub fn insert_known(
        &mut self,
        cx: &Context,
        body: &mut Body,
        listener: &mut dyn Listener,
        op: OpId,
        value: Attr,
    ) -> bool {
        if self.owns(op) {
            self.move_up(body, op);
            return true;
        }
        let block = body.block_of(op).expect("a constant in a block");
        let region = region_for_constants(cx, body, block);
        let result = body.result(op, 0);
        let key = (dialect_of(cx, body, op), value, body.type_of(result));
        if let Some(&first) = self.known.entry(region).or_default().get(&key) {
            let with = body.result(first, 0);
            Rewriter::new(cx, body, listener, Place::Before(op)).replace(op, &[with]);
            body.set_loc(first, Loc::UNKNOWN);
            return false;
        }
        let front = body.entry(region).expect("the region has the constant in it");
        if block != front {
            body.move_op(op, Place::Start(front));
            body.set_loc(op, Loc::UNKNOWN);
        } else if body.previous(op).is_some_and(|before| !self.owns(before)) {
            body.move_op(op, Place::Start(front));
        }
        self.known.entry(region).or_default().insert(key, op);
        self.keys.insert(op, vec![key]);
        true
    }
    /// Moves a constant to the front again, if something else was put before it.
    fn move_up(&self, body: &mut Body, op: OpId) {
        if body.previous(op).is_some_and(|before| !self.owns(before)) {
            let block = body.block_of(op).expect("a constant in a block");
            body.move_op(op, Place::Start(block));
            body.set_loc(op, Loc::UNKNOWN);
        }
    }
    /// Forgets a constant that is going to be erased.
    pub fn forget(&mut self, cx: &Context, body: &Body, op: OpId) {
        let Some(keys) = self.keys.remove(&op) else { return };
        let block = body.block_of(op).expect("a constant in a block");
        if let Some(known) = self.known.get_mut(&region_for_constants(cx, body, block)) {
            known.retain(|key, _| !keys.contains(key));
        }
    }
    /// Folds an operation, and replaces it if its results are known.
    pub fn fold(
        &mut self,
        cx: &Context,
        body: &mut Body,
        listener: &mut dyn Listener,
        op: OpId,
    ) -> Option<Outcome> {
        if self.owns(op) {
            self.move_up(body, op);
            return None;
        }
        let outcome = fold(cx, body, op)?;
        match &outcome {
            Outcome::Changed => listener.modified(cx, body, op),
            Outcome::Known(known) => {
                let values = self.values(cx, body, listener, op, known)?;
                self.forget(cx, body, op);
                Rewriter::new(cx, body, listener, Place::Before(op)).replace(op, &values);
            }
        }
        Some(outcome)
    }
    /// The values that stand for the results of an operation, with constants made where needed.
    fn values(
        &mut self,
        cx: &Context,
        body: &mut Body,
        listener: &mut dyn Listener,
        op: OpId,
        known: &[Folded],
    ) -> Option<SmallVec<[ValueId; 2]>> {
        let block = body.block_of(op).expect("an operation in a block");
        let mut values = SmallVec::new();
        for (at, &one) in known.iter().enumerate() {
            let attr = match one {
                Folded::Value(value) => {
                    values.push(value);
                    continue;
                }
                Folded::Attr(attr) => attr,
            };
            let ty = body.type_of(body.result(op, at));
            // If one can't be made, those that were are left. Nothing uses them, so they are dead.
            let constant = self.constant(cx, body, listener, (block, op), attr, ty)?;
            if body.block_of(constant) == Some(block) && body.first_op(block) != Some(constant) {
                body.move_op(constant, Place::Start(block));
            }
            values.push(body.result(constant, 0));
        }
        Some(values)
    }
    /// Finds or makes a constant that a block can use, in the way of the dialect of an operation.
    pub fn constant(
        &mut self,
        cx: &Context,
        body: &mut Body,
        listener: &mut dyn Listener,
        (block, like): (BlockId, OpId),
        value: Attr,
        ty: Type,
    ) -> Option<OpId> {
        let region = region_for_constants(cx, body, block);
        let front = body.entry(region)?;
        let key = (dialect_of(cx, body, like), value, ty);
        let known = self.known.entry(region).or_default();
        if let Some(&found) = known.get(&key) {
            body.set_loc(found, Loc::UNKNOWN);
            return Some(found);
        }
        let mut rewriter = Rewriter::new(cx, body, listener, Place::Start(front));
        let mut kept = rewriter.constant(like, value, ty, Loc::UNKNOWN)?;
        // Another dialect may have made it, and may have made the same one before.
        let own = (dialect_of(cx, body, kept), value, ty);
        if let Some(&first) = known.get(&own) {
            Rewriter::new(cx, body, listener, Place::Before(kept)).erase(kept);
            body.set_loc(first, Loc::UNKNOWN);
            kept = first;
        }
        let new = [key, own].into_iter().filter(|key| known.insert(*key, kept).is_none());
        self.keys.entry(kept).or_default().extend(new);
        Some(kept)
    }
}
