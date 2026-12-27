//! The work itself, in plain Rust that knows nothing of Python.

/// Returns a greeting for this name.
///
/// ```
/// assert_eq!(forklift_ir::greet("Ada"), "Hello, Ada!");
/// ```
#[must_use]
pub fn greet(name: &str) -> String {
    format!("Hello, {name}!")
}
