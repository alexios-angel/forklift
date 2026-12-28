//! Folds operations and applies patterns until nothing changes any more.
//!
//! The order in which operations are looked at decides what comes out, so it follows
//! `mlir/lib/Transforms/Utils/GreedyPatternRewriteDriver.cpp` of LLVM 23.1.4 step by step.
//!
//! Each body is worked on by itself, because operations in different bodies can't use each other's
//! values.

use std::sync::atomic::{AtomicBool, Ordering};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, Place, RegionId, Source, ValueId};
use forklift_ir::dialect::Trait;
use forklift_ir::rewrite::{Folded, Listener, Outcome, Rewriter, fold};
use rustc_hash::FxHashSet;
use smallvec::SmallVec;

use crate::cse;
use crate::folder::Folder;
use crate::patterns::Patterns;
use crate::regions;
use crate::worklist::Worklist;

/// What is done to the blocks after each round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tidy {
    /// Nothing.
    Nothing,
    /// What can't be reached or isn't used goes.
    Unused,
    /// Blocks that do the same become one, too.
    AndMerge,
}

/// Which operations are looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    /// All.
    All,
    /// Those that were there at the start, and those that patterns make.
    GivenAndNew,
    /// Those that were there at the start.
    Given,
}

/// How to go about it.
#[derive(Clone, Debug)]
pub struct Config<'a> {
    /// Whether the first operation is looked at first, and not the last.
    pub top_down: bool,
    /// What is done to the blocks.
    pub tidy: Tidy,
    /// The number of rounds after which to give up.
    pub max_rounds: Option<usize>,
    /// The number of times that patterns may change something in a round.
    pub max_rewrites: Option<usize>,
    /// Which operations are looked at.
    pub which: Which,
    /// Whether operations are folded.
    pub fold: bool,
    /// Whether each constant is kept only once.
    pub merge_constants: bool,
    /// Whether operations that do the same are merged after each round.
    pub cse: bool,
    /// Set by another thread, or by a pattern, to stop early.
    pub stop: Option<&'a AtomicBool>,
}

impl Default for Config<'_> {
    fn default() -> Self {
        Self {
            top_down: false,
            tidy: Tidy::AndMerge,
            max_rounds: Some(10),
            max_rewrites: None,
            which: Which::All,
            fold: true,
            merge_constants: true,
            cse: false,
            stop: None,
        }
    }
}

/// What came of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Done {
    /// Whether anything is different.
    pub changed: bool,
    /// Whether nothing would change any more.
    pub finished: bool,
}

/// The operations to look at, as others hear of changes.
struct Queue {
    worklist: Worklist,
    /// Nothing outside this region is looked at. Without one, all of the body can be.
    scope: Option<RegionId>,
    which: Which,
    /// The operations that count, unless all do.
    counted: FxHashSet<OpId>,
}

impl Queue {
    fn add_one(&mut self, op: OpId) {
        if self.which == Which::All || self.counted.contains(&op) {
            self.worklist.push(op);
        }
    }
    /// Adds an operation and those around it.
    fn add(&mut self, body: &Body, op: OpId) {
        let mut around = SmallVec::<[OpId; 8]>::new();
        let mut at = Some(op);
        while let Some(op) = at {
            around.push(op);
            let region = body.block_of(op).and_then(|block| body.region_of(block));
            if region == self.scope {
                around.into_iter().for_each(|op| self.add_one(op));
                return;
            }
            at = region.and_then(|region| body.owner(region));
        }
    }
    /// Adds what makes the operands of an operation that goes. It may not be needed any more, or
    /// have only one user left, which some patterns wait for.
    fn add_makers(&mut self, body: &Body, op: OpId) {
        for value in body.operands(op) {
            let Source::Op(maker) = body.source(value) else { continue };
            let mut others = body.uses(value).map(|(user, _)| user).filter(|&user| user != op);
            let first = others.next();
            if others.all(|user| Some(user) == first) {
                self.add(body, maker);
            }
        }
    }
}

impl Listener for Queue {
    fn inserted(&mut self, _: &Context, body: &Body, op: OpId) {
        if self.which == Which::GivenAndNew {
            self.counted.insert(op);
        }
        self.add(body, op);
    }
    fn modified(&mut self, _: &Context, body: &Body, op: OpId) {
        self.add(body, op);
    }
    fn erased(&mut self, _: &Context, body: &Body, op: OpId) {
        self.add_makers(body, op);
        self.worklist.remove(op);
        self.counted.remove(&op);
    }
}

struct Driver<'a> {
    cx: &'a Context,
    body: &'a mut Body,
    patterns: &'a Patterns,
    config: &'a Config<'a>,
    queue: Queue,
}

/// Works on all that is in an operation, and in the bodies inside it.
pub fn run(
    cx: &Context,
    body: &mut Body,
    op: OpId,
    patterns: &Patterns,
    config: &Config<'_>,
) -> Done {
    let mut done = Done { changed: false, finished: true };
    let mut add = |more: Done| {
        done.changed |= more.changed;
        done.finished &= more.finished;
    };
    for region in body.regions(op).to_vec() {
        add(run_region(cx, body, patterns, config, region));
    }
    for stub in body.stubs().filter(|&stub| body.encloses(op, stub)).collect::<Vec<_>>() {
        if let Some(child) = body.child_mut(stub) {
            add(run(cx, child, child.root(), patterns, config));
        }
    }
    done
}

/// Works on all that is in a region, but not in the bodies inside it.
pub fn run_region(
    cx: &Context,
    body: &mut Body,
    patterns: &Patterns,
    config: &Config<'_>,
    region: RegionId,
) -> Done {
    let counted = match config.which {
        Which::All => FxHashSet::default(),
        _ => body.ops_inside(region).into_iter().collect(),
    };
    let worklist = Worklist::default();
    let queue = Queue { worklist, scope: Some(region), which: config.which, counted };
    let mut driver = Driver { cx, body, patterns, config, queue };
    let mut changed = false;
    let mut rounds = 0..config.max_rounds.unwrap_or(usize::MAX);
    while rounds.next().is_some() {
        let more = driver.round(region);
        changed |= more;
        let stopped = driver.is_stopped();
        if stopped || !more {
            return Done { changed, finished: !stopped };
        }
    }
    Done { changed, finished: false }
}

/// Works on some operations, and on those that this leads to. Nothing around the region that they
/// are all in is looked at.
pub fn run_ops(
    cx: &Context,
    body: &mut Body,
    patterns: &Patterns,
    config: &Config<'_>,
    ops: &[OpId],
) -> Done {
    let counted = match config.which {
        Which::All => FxHashSet::default(),
        _ => ops.iter().copied().collect(),
    };
    let scope = common_region(body, ops);
    let queue = Queue { worklist: Worklist::default(), scope, which: config.which, counted };
    let mut driver = Driver { cx, body, patterns, config, queue };
    ops.iter().for_each(|&op| driver.queue.add_one(op));
    let changed = driver.work();
    Done { changed, finished: driver.queue.worklist.is_empty() }
}

/// The innermost region that all operations are in.
fn common_region(body: &Body, ops: &[OpId]) -> Option<RegionId> {
    let around = |op: OpId| {
        let first = body.block_of(op).and_then(|block| body.region_of(block));
        std::iter::successors(first, |&region| body.outer_region(region))
    };
    let (&first, others) = ops.split_first()?;
    around(first).find(|region| others.iter().all(|&op| around(op).any(|one| one == *region)))
}

impl Driver<'_> {
    /// Looks at every operation of a region once, and at those that changes lead to. Tells whether
    /// anything changed.
    fn round(&mut self, region: RegionId) -> bool {
        self.queue.worklist.clear();
        self.fill(region);
        let mut changed =
            regions::erase_unreachable(self.cx, self.body, &mut self.queue, region, true);
        changed |= self.work();
        if self.config.tidy != Tidy::Nothing {
            let merge = self.config.tidy == Tidy::AndMerge;
            changed |= regions::simplify(self.cx, self.body, &mut self.queue, region, merge);
        }
        if self.config.cse {
            changed |= cse::run_region(self.cx, self.body, &mut self.queue, region).any();
        }
        changed
    }
    fn is_stopped(&self) -> bool {
        self.config.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }
    fn fill(&mut self, region: RegionId) {
        let mut folder = Folder::default();
        let mut ops = self.body.ops_inside(region);
        if !self.config.top_down {
            ops = after_what_is_inside(self.body, region);
        }
        for op in ops {
            // Constants are merged now, so that they stay in the order in which they are.
            let value = self.body.op(op).constant(self.cx);
            let value = value.filter(|_| self.config.merge_constants);
            let stays = value.is_none_or(|value| {
                folder.insert_known(self.cx, self.body, &mut self.queue, op, value)
            });
            if stays {
                self.queue.add(self.body, op);
            }
        }
        if self.config.top_down {
            self.queue.worklist.reverse();
        }
    }
    /// Works until nothing is left to look at.
    fn work(&mut self) -> bool {
        let mut changed = false;
        let mut left = self.config.max_rewrites.unwrap_or(usize::MAX);
        while left > 0 && !self.is_stopped() {
            let Some(op) = self.queue.worklist.pop() else { break };
            if self.body.is_dead(self.cx, op) {
                self.rewriter(op).erase(op);
                changed = true;
            } else if self.config.fold && self.fold(op) {
                changed = true;
            } else if self.apply(op) {
                left -= 1;
                changed = true;
            }
        }
        changed
    }
    fn rewriter(&mut self, op: OpId) -> Rewriter<'_> {
        Rewriter::new(self.cx, self.body, &mut self.queue, Place::Before(op))
    }
    fn apply(&mut self, op: OpId) -> bool {
        let patterns = self.patterns;
        patterns.apply(&mut self.rewriter(op), op)
    }
    fn fold(&mut self, op: OpId) -> bool {
        // A constant would be folded to its value, and that be made into a constant, forever.
        let def = self.cx.op_def(self.body.name(op));
        if def.is_some_and(|def| def.has(Trait::ConstantLike)) {
            return false;
        }
        match fold(self.cx, self.body, op) {
            None => false,
            Some(Outcome::Changed) => {
                self.queue.modified(self.cx, self.body, op);
                true
            }
            Some(Outcome::Known(known)) => self.replace(op, &known),
        }
    }
    /// Replaces an operation by what it was folded to, unless a constant can't be made.
    fn replace(&mut self, op: OpId, known: &[Folded]) -> bool {
        let loc = self.body.loc(op);
        let mut rewriter = self.rewriter(op);
        let mut values = SmallVec::<[ValueId; 2]>::new();
        let mut made = SmallVec::<[OpId; 2]>::new();
        for (at, &one) in known.iter().enumerate() {
            let attr = match one {
                Folded::Value(value) => {
                    values.push(value);
                    continue;
                }
                Folded::Attr(attr) => attr,
            };
            let ty = rewriter.body.type_of(rewriter.body.result(op, at));
            let Some(constant) = rewriter.constant(op, attr, ty, loc) else {
                made.into_iter().for_each(|op| rewriter.erase(op));
                return false;
            };
            made.push(constant);
            values.push(rewriter.body.result(constant, 0));
        }
        rewriter.replace(op, &values);
        true
    }
}

/// The operations inside a region, each after those that are inside it.
fn after_what_is_inside(body: &Body, region: RegionId) -> Vec<OpId> {
    let mut found = Vec::new();
    for op in body.region_blocks(region).flat_map(|block| body.block_ops(block)) {
        for &inner in body.regions(op) {
            found.extend(after_what_is_inside(body, inner));
        }
        found.push(op);
    }
    found
}
