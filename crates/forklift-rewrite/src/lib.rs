//! Applies patterns to a module until nothing changes any more.
//!
//! [`greedy::run`] is the driver that `canonicalize` uses. It folds operations, applies
//! [`patterns::Patterns`], and tidies up the blocks with [`regions::simplify`]. [`cse::run`] removes
//! operations that do what an earlier one did.

pub mod cse;
pub mod folder;
pub mod greedy;
pub mod patterns;
pub mod regions;
mod worklist;
