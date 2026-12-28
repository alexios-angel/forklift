//! Every dialect of Forklift in one list, for tools that take any module.

use forklift_ir::dialect::Dialect;

/// All dialects, for [`Context::new`](forklift_ir::Context::new).
#[must_use]
pub fn dialects() -> Vec<Dialect> {
    vec![forklift_cf::dialect(), forklift_func::dialect(), forklift_ub::dialect()]
}
