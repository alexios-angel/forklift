//! MLIR's `test` dialect, which many of its own test files use. Only the command that runs these
//! files knows it.
//!
//! What a declaration can't hold follows `mlir/test/lib/Dialect/Test/*.cpp` of LLVM 23.1.4.

mod checks;
mod directives;
mod dynamic;
mod effects;
mod flow;
mod folds;
mod names;
mod params;
mod passes;
mod syntax;

use forklift_ir::declare::load;
use forklift_ir::dialect::{Dialect, Trait};

pub use dynamic::second_dialect;
pub use passes::passes;

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("test.toml")).expect("right declarations");
    dialect.allows_unknown = true;
    dialect.add_syntax(&syntax::OWN);
    dialect.add_checks(&checks::BEFORE_REGIONS, &checks::AFTER_REGIONS);
    dialect.check_attr = Some(checks::check_attr);
    dialect.op_mut("call").interfaces.symbol_uses = Some(checks::call);
    flow::add(&mut dialect);
    names::add(&mut dialect);
    params::add(&mut dialect);
    dynamic::add(&mut dialect);
    folds::add(&mut dialect);
    effects::add(&mut dialect);
    dialect.directives.extend(directives::FOR_OPS);
    dialect.directives.push(forklift_scf::SWITCH_CASES);
    dialect.conversions.extend(directives::CONVERSIONS);
    for name in ["graph_region", "isolated_graph_region"] {
        dialect.op_mut(name).traits.push(Trait::GraphRegion);
    }
    dialect.op_mut("default_dialect").traits.push(Trait::DefaultDialect);
    dialect
}

#[cfg(test)]
mod tests {
    #[test]
    fn declarations_are_right() {
        assert!(super::dialect().ops.len() > 300);
    }
}
