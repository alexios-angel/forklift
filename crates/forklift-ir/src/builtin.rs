//! The `builtin` dialect: the module, and casts that wait for a conversion to end.

use std::sync::Arc;

use crate::body::OpRef;
use crate::context::Context;
use crate::declare::load;
use crate::dialect::{Dialect, Trait};
use crate::location::{Checked, Diagnostic};

/// The dialect, which every context has.
///
/// # Panics
/// Never: the declarations are part of the program, and a test reads them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("builtin.toml")).expect("right declarations");
    let module = dialect.op_mut("module");
    module.traits.push(Trait::DefaultDialect);
    module.verify = Some(Arc::new(verify_module));
    dialect.op_mut("unrealized_conversion_cast").verify = Some(Arc::new(verify_cast));
    dialect
}

fn verify_module(cx: &Context, op: OpRef<'_>) -> Checked {
    let &[region] = op.regions() else {
        return Err(op.op_error(cx, "requires one region"));
    };
    if op.body.single_block(region).is_none() {
        let message = "region #0 ('bodyRegion') failed to verify constraint: region with 1 blocks";
        return Err(op.op_error(cx, message));
    }
    let entries = cx.entries(op.body.attrs(op.id)).iter();
    match entries.map(|entry| cx.text(entry.0)).find(|name| !name.contains('.')) {
        None => Ok(()),
        Some(name) => Err(Diagnostic::error(
            op.loc(),
            format!(
                "'builtin.module' op can only contain attributes with dialect-prefixed names, \
                 found: '{name}'"
            ),
        )),
    }
}

fn verify_cast(_: &Context, op: OpRef<'_>) -> Checked {
    if op.results().len() == 0 {
        let message = "'builtin.unrealized_conversion_cast' op expected at least one result for \
                       cast operation";
        return Err(Diagnostic::error(op.loc(), message));
    }
    Ok(())
}
