//! Cells that Python's global lock guards.
//!
//! A program in Python looks at a module through many tiny steps. A lock of its own for each of them
//! would cost more than the step. Python runs one thread at a time anyway, so holding its lock is
//! enough. The module tells Python that it needs that lock.

use std::cell::{Ref, RefCell, RefMut};

use pyo3::exceptions::PyImportError;
use pyo3::prelude::*;
use pyo3::{PyVisit, intern};

/// A cell that only the thread with Python's lock can look into. Whoever keeps it open while Python
/// code can run has to expect that this code finds it in use.
pub struct Gil<T>(RefCell<T>);

// SAFETY: whoever opens the cell shows a `Python` or a `PyVisit`, which only the thread with the lock
// has. So no two threads ever use the `RefCell` at once, and each sees what the one before it did. The
// value may go from thread to thread that way, which is what `Send` allows.
#[allow(unsafe_code)]
unsafe impl<T: Send> Sync for Gil<T> {}

impl<T> Gil<T> {
    pub const fn new(value: T) -> Self {
        Self(RefCell::new(value))
    }
    pub fn borrow<'a>(&'a self, _py: Python<'a>) -> Ref<'a, T> {
        self.0.borrow()
    }
    pub fn borrow_mut<'a>(&'a self, _py: Python<'a>) -> RefMut<'a, T> {
        self.0.borrow_mut()
    }
    /// Opens the cell if nobody has it open.
    pub fn try_borrow_mut<'a>(&'a self, _py: Python<'a>) -> Option<RefMut<'a, T>> {
        self.0.try_borrow_mut().ok()
    }
    /// What Python's search for garbage sees. It can come at any moment. What is in use then isn't
    /// garbage, so there is nothing to see in it.
    pub fn visited<'a>(&'a self, _visit: &PyVisit<'a>) -> Option<Ref<'a, T>> {
        self.0.try_borrow().ok()
    }
}

/// Fails if this Python runs without its lock. One that can do so turns the lock on for this module,
/// unless it was told not to.
pub fn ensure_lock(py: Python<'_>) -> PyResult<()> {
    let sys = py.import(intern!(py, "sys"))?;
    match sys.getattr_opt(intern!(py, "_is_gil_enabled"))? {
        Some(is_enabled) if !is_enabled.call0()?.is_truthy()? => {
            let message = "forklift needs Python's global lock: run without `-X gil=0`";
            Err(PyImportError::new_err(message))
        }
        _ => Ok(()),
    }
}
