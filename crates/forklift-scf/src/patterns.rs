//! Simpler loops and conditions.
//!
//! The rules are those of `mlir/lib/Dialect/SCF/IR/SCF.cpp` of LLVM 23.1.4, in their order. The ones
//! that are about casts and sizes of tensors aren't here.

mod if_then;
mod parallel;
mod while_loop;

use forklift_cf::BranchOp;
use forklift_ir::body::{BlockId, Body, OpId, OpRef, Place, RegionId, ValueId};
use forklift_ir::context::Context;
use forklift_ir::dialect::Dialect;
use forklift_ir::region_flow::{fewer_inputs, inline_only_way};
use forklift_ir::rewrite::{Pattern, Rewriter};

use crate::{ExecuteRegionOp, ForOp, YieldOp};

pub use if_then::swap_if_inverted;

type Rule = fn(&mut Rewriter<'_>, OpId) -> Option<()>;

/// The rules for each operation, with their names.
const RULES: [(&str, &[(&str, Rule)]); 7] = [
    ("execute_region", &[("MultiBlockExecuteInliner", inline_blocks)]),
    ("for", &[]),
    ("if", &if_then::RULES),
    ("while", &while_loop::RULES),
    ("index_switch", &[]),
    ("parallel", &parallel::RULES),
    ("forall", &parallel::FORALL_RULES),
];

/// Gives each operation its patterns.
pub fn add(dialect: &mut Dialect) {
    for (op, rules) in RULES {
        let name = format!("scf.{op}");
        let own = rules.iter().map(|&(rule, apply)| Pattern::new(rule, &name, apply));
        let mut patterns: Vec<_> = own.collect();
        // The threads of the others run at once. So no value goes from one round to the next.
        if !matches!(op, "parallel" | "forall") {
            patterns.extend(fewer_inputs(&name));
            patterns.push(inline_if_only_way(op, &name));
        }
        dialect.op_mut(op).canonicalize = patterns;
    }
}

fn inline_if_only_way(op: &str, name: &str) -> Pattern {
    match op {
        "for" => inline_only_way(name, |_, _| true, Some(|op| ForOp(op).lower_bound())),
        "execute_region" => {
            inline_only_way(name, |cx, op| !ExecuteRegionOp(op).no_inline(cx), None)
        }
        _ => inline_only_way(name, |_, _| true, None),
    }
}

// ---- What several rules need --------------------------------------------------------------------

/// The operation that ends the last block of a region.
fn end_of(body: &Body, region: RegionId) -> Option<OpId> {
    body.last_op(body.last_block(region)?)
}

/// The operands of the operation that ends a region. An empty region gives nothing.
fn yielded(body: &Body, region: RegionId) -> Vec<ValueId> {
    end_of(body, region).map_or(Vec::new(), |end| body.operands(end).collect())
}

/// Whether nothing is in a region but the operation that ends it.
fn only_ends(body: &Body, region: RegionId) -> bool {
    let block = body.last_block(region);
    block.is_none_or(|block| body.first_op(block) == body.last_op(block))
}

/// Takes a region away from its operation, for another one.
fn take(rw: &mut Rewriter<'_>, region: RegionId) -> RegionId {
    rw.body.detach_region(region);
    region
}

// ---- execute_region -----------------------------------------------------------------------------

/// Puts the blocks of the region among those of a function, or of another such region.
fn inline_blocks(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let this = ExecuteRegionOp::view(rw.cx, rw.op(op))?;
    if this.no_inline(rw.cx) || !takes_blocks(rw.cx, rw.op(rw.body.parent(op)?)) {
        return None;
    }
    let (region, loc, before) = (this.region(), rw.body.loc(op), rw.body.block_of(op)?);
    let after = rw.split_block(op);
    let entry = rw.body.entry(region)?;
    rw.set_place(Place::End(before));
    rw.insert(BranchOp::make(rw.cx, loc, &[], entry));
    for block in rw.body.region_blocks(region).collect::<Vec<_>>() {
        jump_instead_of_yield(rw, block, after);
    }
    let outer = rw.body.region_of(after)?;
    rw.body.move_blocks(region, outer, Some(after));
    for ty in rw.op(op).result_types().collect::<Vec<_>>() {
        rw.body.add_arg(after, ty, loc);
    }
    let args = rw.body.args(after).to_vec();
    rw.replace(op, &args);
    Some(())
}

/// Whether the region of an operation may have more than one block, joined by jumps.
fn takes_blocks(cx: &Context, op: OpRef<'_>) -> bool {
    ExecuteRegionOp::view(cx, op).is_some()
        || op.def(cx).is_some_and(|def| def.interfaces.function.is_some())
}

fn jump_instead_of_yield(rw: &mut Rewriter<'_>, block: BlockId, to: BlockId) {
    let Some(end) = rw.body.last_op(block) else { return };
    let Some(end_view) = YieldOp::view(rw.cx, rw.op(end)) else { return };
    let values: Vec<_> = end_view.results().collect();
    rw.set_place(Place::Before(end));
    rw.replace_with(end, BranchOp::make(rw.cx, rw.body.loc(end), &values, to));
}
