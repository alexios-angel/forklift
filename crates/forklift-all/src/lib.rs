//! Every dialect and every pass of Forklift, for tools that take any module.

use forklift_ir::dialect::Dialect;
use forklift_passes::pipeline::Registry;

/// All dialects, for [`Context::new`](forklift_ir::Context::new).
#[must_use]
pub fn dialects() -> Vec<Dialect> {
    vec![
        forklift_arith::dialect(),
        forklift_cf::dialect(),
        forklift_func::dialect(),
        forklift_scf::dialect(),
        forklift_ub::dialect(),
    ]
}

/// All passes.
#[must_use]
pub fn passes() -> Registry {
    let passes = forklift_passes::all().into_iter().map(Into::into).collect();
    Registry { passes, ..Registry::default() }
}

/// Runs the examples in Rust that the README has.
#[doc = include_str!("../../../README.md")]
#[cfg(doctest)]
pub struct Readme;
