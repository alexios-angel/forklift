//! What all of Python shares: one context, and Python's objects for what is stored in it.
//!
//! xDSL's types and attributes exist without a context: `i32` is a constant of a module. So there is
//! one context for the whole process, and Python's own `Context` only says which dialects are known.
//! The Rust crates have no global state.

use std::cell::Cell;
use std::sync::{Arc, LazyLock};

use forklift_ir::context::Context;
use forklift_ir::data::{Attr, OpName, Type};
use forklift_ir::dialect::{Dialect, OpDef, ParamDef};
use forklift_ir::location::Diagnostic;
use forklift_ir::text::PrintOptions;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::PyType;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::gil::Gil;

static CONTEXT: LazyLock<Context> = LazyLock::new(|| {
    let context = Context::new(forklift_all::dialects()).with_unregistered(true);
    context.with_ops_in_errors(true, PrintOptions::default())
});

/// The context, with every dialect of Forklift.
pub fn cx() -> &'static Context {
    &CONTEXT
}

/// The classes and objects that stand for what the context has. They live as long as the process.
struct Known {
    types: FxHashMap<Type, Py<PyAny>>,
    attrs: FxHashMap<Attr, Py<PyAny>>,
    ops: FxHashMap<OpName, Py<PyType>>,
    /// The kinds of operation that Python code checks too.
    checked: FxHashSet<OpName>,
    /// By the number of a declaration, for types and for attributes.
    type_classes: FxHashMap<u32, Py<PyType>>,
    attr_classes: FxHashMap<u32, Py<PyType>>,
}

impl Known {
    fn classes(&mut self, is_type: bool) -> &mut FxHashMap<u32, Py<PyType>> {
        if is_type { &mut self.type_classes } else { &mut self.attr_classes }
    }
}

static KNOWN: Gil<Known> = Gil::new(Known {
    types: FxHashMap::with_hasher(FxBuildHasher),
    attrs: FxHashMap::with_hasher(FxBuildHasher),
    ops: FxHashMap::with_hasher(FxBuildHasher),
    checked: FxHashSet::with_hasher(FxBuildHasher),
    type_classes: FxHashMap::with_hasher(FxBuildHasher),
    attr_classes: FxHashMap::with_hasher(FxBuildHasher),
});

pub fn known_type(py: Python<'_>, ty: Type) -> Option<Py<PyAny>> {
    KNOWN.borrow(py).types.get(&ty).map(|found| found.clone_ref(py))
}
pub fn known_attr(py: Python<'_>, attr: Attr) -> Option<Py<PyAny>> {
    KNOWN.borrow(py).attrs.get(&attr).map(|found| found.clone_ref(py))
}
/// Remembers Python's object for an attribute, or for the type that it is. The newest counts, so
/// that a class declared again gets objects of its own.
pub fn remember(py: Python<'_>, attr: Attr, object: &Py<PyAny>) {
    let ty = cx().as_type(attr);
    let old = {
        let known = &mut *KNOWN.borrow_mut(py);
        let old_type = ty.and_then(|ty| known.types.insert(ty, object.clone_ref(py)));
        (known.attrs.insert(attr, object.clone_ref(py)), old_type)
    };
    drop(old); // Python code may run now, so nothing may be open.
}

/// Declares a kind of operation, which is not known by its name before a [`Names`] is told so.
pub fn declare(def: OpDef) -> OpName {
    let (dialect, full) = (def.name.split('.').next().unwrap_or("").to_owned(), def.name.clone());
    let mut own = cx().beside();
    own.load(Dialect { name: dialect, allows_unknown: true, ops: vec![def], ..Dialect::default() });
    own.name(&full)
}
/// The class for operations of a kind, if one was declared in Python.
pub fn op_class(py: Python<'_>, name: OpName) -> Option<Py<PyType>> {
    KNOWN.borrow(py).ops.get(&name).map(|class| class.clone_ref(py))
}
pub fn set_op_class(py: Python<'_>, name: OpName, class: Py<PyType>, checks: bool) {
    let old = {
        let known = &mut *KNOWN.borrow_mut(py);
        if checks {
            known.checked.insert(name)
        } else {
            known.checked.remove(&name)
        };
        known.ops.insert(name, class)
    };
    drop(old);
}
/// Which kinds of operation Python code checks too.
pub fn checked_in_python(py: Python<'_>) -> FxHashSet<OpName> {
    KNOWN.borrow(py).checked.clone()
}
/// Declares a type or attribute, which is not known by its name before a [`Names`] is told so.
pub fn declare_params(
    dialect: &str,
    def: ParamDef,
    is_type: bool,
    class: &Bound<'_, PyType>,
) -> u32 {
    let (dialect, name) = (dialect.to_owned(), def.name.clone());
    let (types, attrs) = if is_type { (vec![def], vec![]) } else { (vec![], vec![def]) };
    let mut own = cx().beside();
    own.load(Dialect { name: dialect.clone(), types, attrs, ..Dialect::default() });
    let number =
        if is_type { own.type_number(&dialect, &name) } else { own.attr_number(&dialect, &name) };
    let number = number.expect("it was just declared");
    KNOWN.borrow_mut(class.py()).classes(is_type).insert(number, class.clone().unbind());
    number
}
/// The class for a type or attribute that was declared in Python.
pub fn attr_class(py: Python<'_>, definition: u32, is_type: bool) -> Option<Py<PyType>> {
    KNOWN.borrow_mut(py).classes(is_type).get(&definition).map(|class| class.clone_ref(py))
}
/// Runs something that needs no Python, so that other threads can use Python meanwhile.
pub fn without_python<T: Send>(py: Python<'_>, work: impl FnOnce() -> T + Send) -> T {
    py.detach(work)
}

/// Something in a module of the package that is written in Python.
pub struct FromPython(PyOnceLock<Py<PyAny>>, &'static str, &'static str);

impl FromPython {
    pub const fn new(module: &'static str, name: &'static str) -> Self {
        Self(PyOnceLock::new(), module, name)
    }
    pub fn get<'py>(&self, py: Python<'py>) -> PyResult<&Bound<'py, PyAny>> {
        let find = || Ok(py.import(self.1)?.getattr(self.2)?.unbind());
        self.0.get_or_try_init(py, find).map(|found| found.bind(py))
    }
    /// An exception of this class.
    pub fn error(&self, py: Python<'_>, message: impl Into<String>) -> PyErr {
        match self.get(py).and_then(|class| class.call1((message.into(),))) {
            Ok(error) => PyErr::from_value(error),
            Err(problem) => problem,
        }
    }
}

thread_local! {
    /// What Python code raised while Rust was reading a text.
    static RAISED: Cell<Option<PyErr>> = const { Cell::new(None) };
}

/// Keeps an exception until Rust has given up reading. Says what it is about, and the place in the
/// text that Python was given, if it is known.
pub fn keep_raised(py: Python<'_>, error: PyErr) -> (String, Option<usize>) {
    let value = error.value(py);
    let about = |name| value.getattr(name).ok();
    let problem = about("msg").and_then(|text| text.extract().ok());
    let place = about("place").and_then(|place| place.extract().ok());
    let problem = problem.unwrap_or_else(|| value.to_string());
    RAISED.set(Some(error));
    (problem, place)
}
/// What is wrong with a text, as Python's exception for it.
pub fn parse_error(py: Python<'_>, problems: &[Diagnostic]) -> PyErr {
    let raised = RAISED.take();
    let text = problems.iter().map(|one| one.render(cx())).collect::<String>();
    let first = problems.first();
    let problem = first.map_or("", |one| one.message.as_str());
    let place = first.and_then(|one| one.loc.offset());
    let made = PARSE_ERROR.get(py).and_then(|class| class.call1((text, problem, place)));
    let is_about_text = |error: &PyErr| {
        error.is_instance_of::<PyValueError>(py)
            || PARSE_ERROR.get(py).is_ok_and(|class| error.is_instance(py, class))
            || VERIFY_EXCEPTION.get(py).is_ok_and(|class| error.is_instance(py, class))
    };
    match (made, raised) {
        (Err(error), _) => error,
        (Ok(made), None) => PyErr::from_value(made),
        (Ok(made), Some(cause)) if is_about_text(&cause) => {
            let error = PyErr::from_value(made);
            error.set_cause(py, Some(cause));
            error
        }
        // A mistake in the code that reads, and none in the text.
        (Ok(_), Some(mistake)) => mistake,
    }
}

pub static VERIFY_EXCEPTION: FromPython =
    FromPython::new("forklift.utils.exceptions", "VerifyException");
pub static PARSE_ERROR: FromPython = FromPython::new("forklift.utils.exceptions", "ParseError");

/// What is wrong with a module, as Python's exception for it.
pub fn verify_error(py: Python<'_>, problem: &Diagnostic) -> PyErr {
    VERIFY_EXCEPTION.error(py, problem.render(cx()))
}

/// A context of Python: which operations, types and attributes are known by which name.
#[pyclass(frozen, module = "forklift._native", name = "Names")]
pub struct Names(Gil<Arc<Context>>);

impl Names {
    pub fn of(context: &Context) -> Self {
        Self(Gil::new(Arc::new(context.clone())))
    }
    pub fn context(&self, py: Python<'_>) -> Arc<Context> {
        Arc::clone(&self.0.borrow(py))
    }
    fn change(&self, py: Python<'_>, change: impl FnOnce(&mut Context)) {
        change(Arc::make_mut(&mut self.0.borrow_mut(py)));
    }
}

#[pymethods]
impl Names {
    #[new]
    fn new() -> Self {
        Self(Gil::new(Arc::new(cx().beside())))
    }
    /// A copy that can learn more names.
    fn copy(&self, py: Python<'_>) -> Self {
        Self(Gil::new(self.context(py)))
    }
    /// Makes one kind of operation known.
    fn know_op(&self, py: Python<'_>, kind: u32) -> PyResult<()> {
        let name = cx().op_numbered(kind).ok_or_else(unknown_number)?;
        self.change(py, |cx| cx.know_op(name));
        Ok(())
    }
    /// Makes one type or attribute known that was declared in Python.
    fn know_attribute(&self, py: Python<'_>, number: u32, is_type: bool) -> PyResult<()> {
        attr_class(py, number, is_type).ok_or_else(unknown_number)?;
        self.change(py, |cx| if is_type { cx.know_type(number) } else { cx.know_attr(number) });
        Ok(())
    }
    /// Says whether what isn't known is let in.
    fn allow_unregistered(&self, py: Python<'_>, allow: bool) {
        self.change(py, |cx| cx.allow_unregistered(allow));
    }
}

pub fn unknown_number() -> PyErr {
    pyo3::exceptions::PyValueError::new_err("this number stands for nothing")
}
