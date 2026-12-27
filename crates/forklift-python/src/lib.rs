//! What Python sees of `forklift-ir`. Only conversions belong here.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

create_exception!(forklift, ForkliftError, PyException, "What is wrong with a module.");

/// The compiled half of the package.
#[pymodule]
mod _native {
    use forklift_ir::Context;
    use forklift_ir::body::Body;
    use forklift_ir::text::{PrintOptions, parse, print_op};
    use forklift_ir::verify::verify;
    use pyo3::prelude::*;

    #[pymodule_export]
    use super::ForkliftError;

    /// A module and everything in it.
    #[pyclass]
    struct Module {
        cx: Context,
        body: Body,
    }

    #[pymethods]
    impl Module {
        /// Reads a module from text.
        #[staticmethod]
        #[pyo3(signature = (text, *, name = "<string>", allow_unregistered = false))]
        fn from_text(text: &str, name: &str, allow_unregistered: bool) -> PyResult<Self> {
            let cx = Context::new(Vec::new()).with_unregistered(allow_unregistered);
            let source = cx.add_source(name, text);
            let body = parse(&cx, source, 0..text.len()).map_err(|errors| {
                let all: String = errors.iter().map(|error| error.render(&cx)).collect();
                ForkliftError::new_err(all)
            })?;
            let module = Self { cx, body };
            module.verify()?;
            Ok(module)
        }
        /// Checks that the module is well formed.
        fn verify(&self) -> PyResult<()> {
            let root = self.body.op(self.body.root());
            verify(&self.cx, root).map_err(|error| ForkliftError::new_err(error.render(&self.cx)))
        }
        fn __str__(&self) -> String {
            let root = self.body.op(self.body.root());
            print_op(&self.cx, root, &PrintOptions::default())
        }
    }
}
