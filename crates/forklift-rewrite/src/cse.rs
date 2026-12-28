//! Common subexpression elimination: an operation that does what an earlier one did goes, and the
//! results of the earlier one are used instead.
//!
//! What it does follows `mlir/lib/Transforms/Utils/CSE.cpp` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, OpRef, Place, RegionId, ValueId};
use forklift_ir::declare::Effect;
use forklift_ir::dialect::Trait;
use forklift_ir::dominance::{Dominance, in_order};
use forklift_ir::equal::{hash, is_equal};
use forklift_ir::rewrite::{Listener, Rewriter, Silent};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

/// How many operations went.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Gone {
    /// Those that did what an earlier one did.
    pub same: usize,
    /// Those that nobody needed.
    pub dead: usize,
}

impl Gone {
    /// Whether any did.
    #[must_use]
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

/// Works on all that is in an operation, and in the bodies inside it.
pub fn run(cx: &Context, body: &mut Body, op: OpId) -> Gone {
    let mut listener = Silent;
    let mut driver = Driver::new(cx, body, &mut listener, op);
    for region in driver.body.regions(op).to_vec() {
        driver.region(region);
    }
    let mut gone = driver.gone;
    for stub in body.stubs().filter(|&stub| body.encloses(op, stub)).collect::<Vec<_>>() {
        if let Some(child) = body.child_mut(stub) {
            let more = run(cx, child, child.root());
            gone.same += more.same;
            gone.dead += more.dead;
        }
    }
    gone
}

/// Works on all that is in a region, but not in the bodies inside it.
pub fn run_region(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
) -> Gone {
    let Some(owner) = body.owner(region) else { return Gone::default() };
    let mut driver = Driver::new(cx, body, listener, owner);
    driver.region(region);
    driver.gone
}

/// The operations whose results can be used where the driver is.
#[derive(Default)]
struct Known {
    /// They are found by a number that is the same for operations that do the same. The latest is
    /// the last.
    ops: FxHashMap<u64, SmallVec<[OpId; 1]>>,
    /// The numbers, in the order in which operations were added.
    order: Vec<u64>,
}

impl Known {
    fn find(&self, cx: &Context, body: &Body, op: OpId) -> Option<OpId> {
        let all = self.ops.get(&hash(cx, body, op))?;
        all.iter().rev().copied().find(|&known| known == op || is_equal(cx, body, known, op))
    }
    fn add(&mut self, cx: &Context, body: &Body, op: OpId) {
        let number = hash(cx, body, op);
        self.ops.entry(number).or_default().push(op);
        self.order.push(number);
    }
    /// Forgets all but the first few.
    fn shorten(&mut self, count: usize) {
        for number in self.order.drain(count..).rev() {
            self.ops.get_mut(&number).expect("it was added").pop();
        }
    }
}

struct Driver<'a> {
    cx: &'a Context,
    body: &'a mut Body,
    listener: &'a mut dyn Listener,
    dominance: Dominance,
    known: Known,
    /// For an operation that reads: up to where the block was searched for writes after it, and
    /// whether there was one.
    searched: FxHashMap<OpId, (Option<OpId>, bool)>,
    gone: Gone,
}

impl<'a> Driver<'a> {
    fn new(cx: &'a Context, body: &'a mut Body, listener: &'a mut dyn Listener, op: OpId) -> Self {
        let dominance = Dominance::new(body, op);
        let (known, searched, gone) = Default::default();
        Self { cx, body, listener, dominance, known, searched, gone }
    }
    fn region(&mut self, region: RegionId) {
        let Some(entry) = self.body.entry(region) else { return };
        if self.body.single_block(region).is_some() {
            let outside = self.known.order.len();
            self.block(entry, in_order(self.cx, self.body, entry));
            self.known.shorten(outside);
            return;
        }
        // What was known before the blocks around this one, and how many blocks are still in them.
        let mut around = Vec::<(usize, usize)>::new();
        for (block, size) in self.dominance.tree(self.body, region) {
            while around.last().is_some_and(|&(_, left)| left == 0) {
                self.leave(&mut around);
            }
            if let Some((_, left)) = around.last_mut() {
                *left -= size;
            }
            around.push((self.known.order.len(), size - 1));
            self.block(block, true);
        }
        while !around.is_empty() {
            self.leave(&mut around);
        }
    }
    fn leave(&mut self, around: &mut Vec<(usize, usize)>) {
        if let Some((outside, _)) = around.pop() {
            self.known.shorten(outside);
        }
    }
    fn block(&mut self, block: BlockId, in_order: bool) {
        let mut next = self.body.first_op(block);
        while let Some(op) = next {
            next = self.body.next(op);
            if self.body.is_dead(self.cx, op) {
                self.erase(op);
                self.gone.dead += 1;
                continue;
            }
            self.inside(op);
            self.op(op, in_order);
        }
        self.searched.clear();
    }
    fn inside(&mut self, op: OpId) {
        let regions = self.body.regions(op).to_vec();
        if regions.is_empty() || self.body.child(op).is_some() {
            return;
        }
        let def = self.cx.op_def(self.body.name(op));
        if def.is_none_or(|def| def.has(Trait::IsolatedFromAbove)) {
            // Nothing from outside may be used inside.
            let outside = std::mem::take(&mut self.known);
            regions.into_iter().for_each(|region| self.region(region));
            self.known = outside;
        } else {
            regions.into_iter().for_each(|region| self.region(region));
        }
    }
    /// Looks for an earlier operation that did the same.
    fn op(&mut self, op: OpId, in_order: bool) {
        let this = self.body.op(op);
        let is_end = this.def(self.cx).is_some_and(|def| def.has(Trait::Terminator));
        let has_blocks = |&region| self.body.region_blocks(region).nth(1).is_some();
        if is_end || self.body.child(op).is_some() || self.body.regions(op).iter().any(has_blocks) {
            return;
        }
        let leaves_memory_alone = this.leaves_memory_alone(self.cx);
        if !leaves_memory_alone && !only_reads(self.cx, this) {
            return;
        }
        let known = self.known.find(self.cx, self.body, op).filter(|&known| {
            leaves_memory_alone
                || self.body.block_of(known) == self.body.block_of(op)
                    && !self.is_written_between(known, op)
        });
        match known {
            Some(known) => self.replace(op, known, in_order),
            None => self.known.add(self.cx, self.body, op),
        }
    }
    fn replace(&mut self, op: OpId, known: OpId, in_order: bool) {
        if self.body.loc(known).is_unknown() {
            self.body.set_loc(known, self.body.loc(op));
        }
        self.gone.same += 1;
        let results: SmallVec<[ValueId; 2]> = self.body.results(known).collect();
        if in_order {
            self.rewriter(op).replace(op, &results);
            return;
        }
        // Some uses may come before the operation. To change what is known already isn't possible.
        let olds: SmallVec<[ValueId; 2]> = self.body.results(op).collect();
        for (old, new) in olds.into_iter().zip(results) {
            let mut users: Vec<_> = self.body.uses(old).map(|(user, _)| user).collect();
            users.retain(|&user| self.known.find(self.cx, self.body, user).is_none());
            self.rewriter(op).replace_uses_if(old, new, |_, user| users.contains(&user));
        }
        if self.body.all_unused(op) {
            self.erase(op);
        }
    }
    fn rewriter(&mut self, op: OpId) -> Rewriter<'_> {
        Rewriter::new(self.cx, self.body, self.listener, Place::Before(op))
    }
    fn erase(&mut self, op: OpId) {
        self.rewriter(op).erase(op);
    }
    /// Whether something between two operations of a block may write to memory.
    ///
    /// Any write counts, also one to memory that can't be what is read. MLIR looks at the kind of
    /// memory, which effects don't have here yet.
    fn is_written_between(&mut self, from: OpId, to: OpId) -> bool {
        let start = match self.searched.get(&from) {
            Some((_, true)) => return true,
            Some((last, false)) => *last,
            None => self.body.next(from),
        };
        let ops = std::iter::successors(start, |&op| self.body.next(op));
        let writer = ops.take_while(|&op| op != to).find(|&op| {
            let touches = self.body.op(op).touches_deep(self.cx);
            touches.is_none_or(|all| all.iter().any(|touch| touch.effect == Effect::Write))
        });
        // The later one is about to go, so the search can only go on from the one before it.
        self.searched.insert(from, (self.body.previous(to), writer.is_some()));
        writer.is_some()
    }
}

fn only_reads(cx: &Context, op: OpRef<'_>) -> bool {
    let touches = op.touches(cx);
    let is_read = |all: Vec<_>| {
        all.iter().all(|touch: &forklift_ir::effects::Touch| touch.effect == Effect::Read)
    };
    touches.is_some_and(|all| !all.is_empty() && is_read(all))
}
