//! `strip-debuginfo`: forgets where operations came from.

use forklift_ir::body::{Body, OpId};
use forklift_ir::location::Loc;

use crate::pass::Pass;

/// The pass.
pub fn strip() -> Pass {
    Pass::new("strip-debuginfo", "Strip debug info from all operations", |job| {
        job.body.each_body(job.op, &mut |body, top| {
            body.with_inside(top).into_iter().for_each(|op| forget_places(body, op));
        });
        Ok(())
    })
    .titled("StripDebugInfoPass")
}

fn forget_places(body: &mut Body, op: OpId) {
    body.set_loc(op, Loc::UNKNOWN);
    for block in body.blocks_in(op) {
        for index in 0..body.args(block).len() {
            body.set_arg_loc(block, index, Loc::UNKNOWN);
        }
    }
}
