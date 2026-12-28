//! Applies patterns to a module until nothing changes any more.
//!
//! [`greedy::run`] is the driver that `canonicalize` uses. It folds operations, applies
//! [`patterns::Patterns`], and tidies up the blocks with [`regions::simplify`]. [`cse::run`] removes
//! operations that do what an earlier one did, [`dead::erase_dead`] those that nobody needs, and
//! [`motion`] moves operations out of loops, into branches, and after what they need.

pub mod cse;
pub mod dead;
pub mod folder;
pub mod greedy;
pub mod motion;
pub mod patterns;
pub mod regions;
mod worklist;
