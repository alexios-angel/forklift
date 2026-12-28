//! `trivial-dce`: removes operations that nobody needs and blocks that can't be reached.
//!
//! It follows `mlir/lib/Transforms/TrivialDeadCodeElimination.cpp` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId};
use forklift_ir::rewrite::Silent;
use forklift_rewrite::{dead, regions};

use crate::options::{Kind, OptionDef};
use crate::pass::{Job, Pass};

/// The pass.
pub fn pass() -> Pass {
    let options = [
        OptionDef::new("recursive", Kind::Flag, true, "Recursively visit nested regions"),
        OptionDef::new("remove-blocks", Kind::Flag, true, "Remove unreachable blocks"),
    ];
    let summary = "Remove trivially dead operations and blocks";
    Pass::with_options("trivial-dce", summary, options, |setup| {
        let deep = setup.options.flag("recursive");
        let blocks = setup.options.flag("remove-blocks");
        Ok(Box::new(move |job| {
            run(job, deep, blocks);
            Ok(())
        }))
    })
    .titled("TrivialDeadCodeEliminationPass")
}

fn run(job: &mut Job<'_>, deep: bool, blocks: bool) {
    let cx = job.cx;
    if deep {
        job.body.each_body(job.op, &mut |body, op| clean(cx, body, op, deep, blocks));
    } else {
        clean(cx, job.body, job.op, deep, blocks);
    }
}

fn clean(cx: &Context, body: &mut Body, op: OpId, deep: bool, blocks: bool) {
    for region in body.regions(op).to_vec() {
        if blocks {
            regions::erase_unreachable(cx, body, &mut Silent, region, deep);
        }
        dead::erase_dead(cx, body, region, deep);
    }
}
