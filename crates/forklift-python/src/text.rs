//! How text looks.

use forklift_ir::text::PrintOptions;
use pyo3::prelude::*;

/// How to write operations.
#[pyclass(frozen, module = "forklift._native")]
pub struct Style(pub PrintOptions);

#[pymethods]
impl Style {
    #[new]
    #[pyo3(signature = (*, generic = false, locations = false, properties_as_attributes = false))]
    fn new(generic: bool, locations: bool, properties_as_attributes: bool) -> Self {
        Self(PrintOptions {
            generic,
            locations,
            properties_as_attributes,
            // The classes in Python write their operations as xDSL does, right or wrong.
            keep_syntax_of_right_ones: true,
            ..PrintOptions::default()
        })
    }
}
