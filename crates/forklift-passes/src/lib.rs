//! Runs passes over a module, and has the passes that work for any dialect.
//!
//! A [`Pass`](pass::Pass) is a name, options and a function. A [`Pipeline`](pipeline::Pipeline) says
//! which of them run on what, and [`Ready::run`](run::Ready::run) runs it.

mod canonicalize;
mod cse;
pub mod options;
pub mod pass;
pub mod pipeline;
pub mod run;

use pass::Pass;

/// All passes of this crate.
#[must_use]
pub fn all() -> Vec<Pass> {
    vec![canonicalize::pass(), cse::pass()]
}
