//! Reading and writing text.

use std::sync::Arc;

use forklift_ir::body::OpId;
use forklift_ir::ids::Id as _;
use forklift_ir::text::{PrintOptions, parse, parse_attr, parse_file, parse_type};
use pyo3::prelude::*;

use crate::arena::Arena;
use crate::attribute::{show_attr, show_type};
use crate::operation::Operation;
use crate::state::{Names, parse_error, without_python};

/// How to write operations.
#[pyclass(frozen, module = "forklift._native")]
pub struct Style(pub PrintOptions);

#[pymethods]
impl Style {
    #[new]
    #[pyo3(signature = (*, generic, locations))]
    fn new(generic: bool, locations: bool) -> Self {
        Self(PrintOptions { generic, locations, ..PrintOptions::default() })
    }
}

/// Reads a file's text. The result is a module, and without `is_module` it is the module that holds
/// what the text has.
#[pyfunction]
pub fn read_text(
    py: Python<'_>,
    names: &Bound<'_, Names>,
    text: &str,
    file: &str,
    is_module: bool,
) -> PyResult<Py<Operation>> {
    let known = names.get().context(py);
    let body = without_python(py, || {
        let source = known.add_source(file, text);
        let read = if is_module { parse } else { parse_file };
        read(&known, source, 0..text.len())
    });
    let body = body.map_err(|problems| parse_error(py, &problems))?;
    Arena::handle(&Arena::of_body(py, Arc::new(body))?, py, OpId::new(0))
}

/// Reads one attribute.
#[pyfunction]
pub fn read_attribute(py: Python<'_>, names: &Bound<'_, Names>, text: &str) -> PyResult<Py<PyAny>> {
    let attr = parse_attr(&names.get().context(py), text);
    show_attr(py, attr.map_err(|problem| parse_error(py, &[*problem]))?)
}

/// Reads one type.
#[pyfunction]
pub fn read_type(py: Python<'_>, names: &Bound<'_, Names>, text: &str) -> PyResult<Py<PyAny>> {
    let ty = parse_type(&names.get().context(py), text);
    show_type(py, ty.map_err(|problem| parse_error(py, &[*problem]))?)
}
