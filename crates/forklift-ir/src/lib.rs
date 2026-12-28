//! The core of Forklift: the IR, its checks and its text.

pub mod affine;
pub mod body;
pub mod builtin;
pub mod context;
pub mod data;
pub mod declare;
pub mod dialect;
pub mod dominance;
pub mod float;
pub mod ids;
pub mod int;
pub mod location;
mod store;
pub mod text;
pub mod verify;

pub use context::Context;
