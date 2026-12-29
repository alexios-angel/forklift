//! The core of Forklift: the IR, its checks and its text.

pub mod affine;
pub mod body;
pub mod builtin;
pub mod context;
pub mod data;
pub mod declare;
pub mod dialect;
pub mod dominance;
pub mod effects;
pub mod equal;
pub mod float;
pub mod function;
pub mod ids;
pub mod int;
pub mod interfaces;
pub mod location;
pub mod region_flow;
pub mod replace;
pub mod rewrite;
mod store;
pub mod symbol;
pub mod text;
pub mod verify;

pub use context::Context;
