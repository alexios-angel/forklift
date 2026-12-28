//! The `builtin` dialect: the module, and casts that wait for a conversion to end.

use std::sync::Arc;

use crate::body::OpRef;
use crate::context::Context;
use crate::declare::load;
use crate::dialect::{Dialect, Trait};
use crate::location::Checked;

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
    let entries = cx.entries(op.body.attrs(op.id)).iter();
    match entries.map(|entry| cx.text(entry.0)).find(|name| !name.contains('.')) {
        None => Ok(()),
        Some(name) => {
            let message = "can only contain attributes with dialect-prefixed names, found: ";
            Err(op.op_error(cx, &format!("{message}'{name}'")))
        }
    }
}

fn verify_cast(cx: &Context, op: OpRef<'_>) -> Checked {
    if op.results().len() == 0 {
        return Err(op.op_error(cx, "expected at least one result for cast operation"));
    }
    Ok(())
}
