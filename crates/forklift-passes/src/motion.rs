//! Passes that move operations: `loop-invariant-code-motion`, `control-flow-sink` and
//! `topological-sort`.

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId};
use forklift_ir::dialect::Trait;
use forklift_rewrite::motion;

use crate::pass::Pass;

/// `loop-invariant-code-motion`
pub fn hoist() -> Pass {
    let summary = "Hoist loop invariant instructions outside of the loop";
    Pass::new("loop-invariant-code-motion", summary, |job| {
        let cx = job.cx;
        job.body.each_body(job.op, &mut |body, op| {
            motion::hoist(cx, body, op);
        });
        Ok(())
    })
    .titled("LoopInvariantCodeMotionPass")
}

/// `control-flow-sink`
pub fn sink() -> Pass {
    Pass::new("control-flow-sink", "Sink operations into conditional blocks", |job| {
        let (cx, mut count) = (job.cx, 0);
        job.body.each_body(job.op, &mut |body, op| count += motion::sink(cx, body, op));
        job.count(0, count);
        Ok(())
    })
    .titled("ControlFlowSinkPass")
    .counting(&[("num-sunk", "Number of operations sunk")])
}

/// `topological-sort`
pub fn sort() -> Pass {
    let summary = "Sort regions without SSA dominance in topological order";
    Pass::new("topological-sort", summary, |job| {
        let cx = job.cx;
        job.body.each_body(job.op, &mut |body, top| {
            body.with_inside(top).into_iter().for_each(|op| sort_in(cx, body, op));
        });
        Ok(())
    })
    .titled("TopologicalSortPass")
}

fn sort_in(cx: &Context, body: &mut Body, op: OpId) {
    let def = cx.op_def(body.name(op));
    if def.is_some_and(|def| def.has(Trait::GraphRegion)) {
        for block in body.blocks_in(op) {
            motion::sort(cx, body, block);
        }
    }
}
