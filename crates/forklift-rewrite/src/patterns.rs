//! Patterns in the order in which they are tried.
//!
//! The order follows `mlir/lib/Rewrite/PatternApplicator.cpp` of LLVM 23.1.4.

use std::cmp::Reverse;

use forklift_ir::Context;
use forklift_ir::body::{OpId, Place};
use forklift_ir::data::OpName;
use forklift_ir::dialect::Dialect;
use forklift_ir::rewrite::{Pattern, Rewriter};
use rustc_hash::FxHashMap;

/// Patterns, sorted by what they look at.
#[derive(Default)]
pub struct Patterns {
    all: Vec<Pattern>,
    /// The patterns to try for the operations that some are made for, by their numbers.
    by_name: FxHashMap<OpName, Vec<usize>>,
    /// The patterns to try for all others.
    for_any: Vec<usize>,
}

impl Patterns {
    /// Sorts patterns. Of those with the same benefit the first is tried first.
    #[must_use]
    pub fn new(cx: &Context, mut all: Vec<Pattern>) -> Self {
        all.sort_by_key(|pattern| Reverse(pattern.benefit));
        let mut by_name = FxHashMap::<_, Vec<_>>::default();
        let mut for_any = Vec::new();
        for (number, pattern) in all.iter().enumerate() {
            match &pattern.root {
                Some(root) => by_name.entry(cx.name(root)).or_default().push(number),
                None => for_any.push(number),
            }
        }
        for own in by_name.values_mut() {
            own.extend(&for_any);
            // One for a single kind of operation comes before one for all with the same benefit.
            own.sort_by_key(|&number| (Reverse(all[number].benefit), all[number].root.is_none()));
        }
        Self { all, by_name, for_any }
    }
    /// The patterns that bring the operations of dialects into their usual form.
    pub fn canonical(cx: &Context, wanted: impl Fn(&Dialect) -> bool) -> Vec<Pattern> {
        let dialects = || cx.dialects().filter(|dialect| wanted(dialect));
        let whole = dialects().flat_map(|dialect| dialect.canonicalize.iter());
        let mut ops: Vec<_> = dialects().flat_map(|dialect| &dialect.ops).collect();
        ops.sort_by(|a, b| a.name.cmp(&b.name));
        whole.chain(ops.into_iter().flat_map(|op| &op.canonicalize)).cloned().collect()
    }
    /// Applies the first pattern that fits an operation. Tells whether one did.
    pub fn apply(&self, rewriter: &mut Rewriter<'_>, op: OpId) -> bool {
        let name = rewriter.body.name(op);
        self.by_name.get(&name).unwrap_or(&self.for_any).iter().any(|&number| {
            rewriter.set_place(Place::Before(op));
            (self.all[number].apply)(rewriter, op).is_some()
        })
    }
}
