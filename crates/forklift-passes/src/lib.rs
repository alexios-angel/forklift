//! Runs passes over a module, and has the passes that work for any dialect.
//!
//! A [`Pass`](pass::Pass) is a name, options and a function. A [`Pipeline`](pipeline::Pipeline) says
//! which of them run on what, and [`Ready::run`](run::Ready::run) runs it.

mod canonicalize;
mod cse;
mod dead;
mod debuginfo;
mod motion;
pub mod options;
pub mod pass;
pub mod pipeline;
mod report;
pub mod run;
mod symbols;

use pass::Pass;

/// All passes of this crate.
#[must_use]
pub fn all() -> Vec<Pass> {
    vec![
        canonicalize::pass(),
        cse::pass(),
        dead::pass(),
        debuginfo::strip(),
        motion::hoist(),
        motion::sink(),
        motion::sort(),
        report::print_module(),
        report::print_counts(),
        symbols::erase_unused(),
        symbols::make_private(),
    ]
}
