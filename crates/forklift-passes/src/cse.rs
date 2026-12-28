//! `cse`: removes operations that do what an earlier one did, and those that nobody needs.

use forklift_rewrite::cse;

use crate::pass::Pass;

/// The pass.
pub fn pass() -> Pass {
    Pass::new("cse", "Eliminate common sub-expressions", |job| {
        let gone = cse::run(job.cx, job.body, job.op);
        job.count(0, gone.same);
        job.count(1, gone.dead);
        Ok(())
    })
    .titled("CSEPass")
    .counting(&[
        ("num-cse'd", "Number of operations CSE'd"),
        ("num-dce'd", "Number of operations DCE'd"),
    ])
}
