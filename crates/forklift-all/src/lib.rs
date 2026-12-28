//! Every dialect of Forklift in one list, for tools that take any module.

use forklift_ir::dialect::Dialect;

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

/// Runs the examples in Rust that the README has.
#[doc = include_str!("../../../README.md")]
#[cfg(doctest)]
pub struct Readme;
