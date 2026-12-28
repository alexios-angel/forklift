//! The half of the Python package that is written in Rust.
//!
//! What Python sees of a module are *handles*: small objects that say in which arena something is,
//! and where. The other half, in `python/forklift`, adds to them what xDSL's classes can do besides.

use pyo3::create_exception;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyType;

mod arena;
mod attribute;
mod block;
mod copy;
mod gil;
mod names;
mod operation;
mod parser;
mod places;
mod region;
mod state;
mod text;
mod value;
mod views;
mod writer;

create_exception!(
    forklift,
    ErasedError,
    PyRuntimeError,
    "What a handle stood for was erased from its module."
);

/// `class[item]`, for type checkers. It means the same as the class.
fn alias(class: &Bound<'_, PyType>, item: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let types = class.py().import("types")?;
    Ok(types.getattr("GenericAlias")?.call1((class, item))?.unbind())
}

/// The compiled half of the package.
#[pymodule(gil_used = true)]
mod _native {
    use pyo3::prelude::*;

    #[pymodule_init]
    fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
        crate::gil::ensure_lock(module.py())
    }

    #[pymodule_export]
    use super::ErasedError;
    #[pymodule_export]
    use super::attribute::{Attribute, declare_attribute, rust_attribute};
    #[pymodule_export]
    use super::block::Block;
    #[pymodule_export]
    use super::operation::{Operation, bare_kind, declare_operation, rust_kind};
    #[pymodule_export]
    use super::parser::TextReader;
    #[pymodule_export]
    use super::places::{AttributeField, PartField, Places};
    #[pymodule_export]
    use super::region::Region;
    #[pymodule_export]
    use super::state::{Names, about_text, part_of_text};
    #[pymodule_export]
    use super::text::Style;
    #[pymodule_export]
    use super::value::{BlockArgument, ErasedSSAValue, OpResult, SSAValue, Use, Uses};
    #[pymodule_export]
    use super::views::{AttributeMap, OpOperands, Siblings, Walk};
    #[pymodule_export]
    use super::writer::Writer;
}
