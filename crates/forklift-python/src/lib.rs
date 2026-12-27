//! What Python sees of `forklift-ir`. Only conversions belong here.
//!
//! A module's operations stay in Rust. Python gets *handles*: small objects that say which module
//! they mean, and where in it.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

mod block;
mod data;
mod module;
mod new;
mod operation;

create_exception!(forklift, ForkliftError, PyException, "What is wrong with a module.");
create_exception!(
    forklift,
    RemovedError,
    ForkliftError,
    "What a handle stood for was erased from its module."
);

/// An error with a message.
fn wrong(message: impl Into<String>) -> PyErr {
    ForkliftError::new_err(message.into())
}

/// The compiled half of the package.
#[pymodule]
mod _native {
    #[pymodule_export]
    use super::block::{Block, Region, Use, Value};
    #[pymodule_export]
    use super::data::{Attribute, Context, Type};
    #[pymodule_export]
    use super::module::{Module, Walk};
    #[pymodule_export]
    use super::new::Op;
    #[pymodule_export]
    use super::operation::Operation;
    #[pymodule_export]
    use super::{ForkliftError, RemovedError};
}
