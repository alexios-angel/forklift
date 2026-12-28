//! MLIR's `test` dialect, which many of its own test files use. Only the command that runs these
//! files knows it.
//!
//! What a declaration can't hold follows `mlir/test/lib/Dialect/Test/*.cpp` of LLVM 23.1.4.

use forklift_ir::declare::load;
use forklift_ir::dialect::Dialect;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("test.toml")).expect("right declarations");
    dialect.allows_unknown = true;
    dialect
}

#[cfg(test)]
mod tests {
    #[test]
    fn declarations_are_right() {
        assert!(super::dialect().ops.len() > 300);
    }
}
