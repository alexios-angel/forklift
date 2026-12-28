//! What all of Python shares: one context, and Python's objects for what is stored in it.
//!
//! xDSL's types and attributes exist without a context: `i32` is a constant of a module. So there is
//! one context for the whole process, and Python's own `Context` only says which dialects are known.
//! The Rust crates have no global state.

use std::cell::Cell;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use forklift_ir::context::Context;
use forklift_ir::data::{Attr, OpName, Type};
use forklift_ir::dialect::{Dialect, OpDef, ParamDef};
use forklift_ir::location::{Diagnostic, Loc};
use forklift_ir::text::{PrintOptions, token_end};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBytes, PyType};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::gil::Gil;
use crate::places::Plan;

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
    /// What constructors have to know, by the address of the class. The class is kept too, so that no
    /// other one can get its address.
    plans: FxHashMap<usize, (Py<PyType>, Arc<Plan>)>,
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
    plans: FxHashMap::with_hasher(FxBuildHasher),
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

/// Of several equal objects, the one that Python used last is given back, so that what it puts into an
/// operation is also what it finds there.
pub fn prefer(attr: Attr, object: &Bound<'_, PyAny>) {
    let py = object.py();
    let is_stand_in = |old: &Py<PyAny>| {
        !old.is(object) && old.bind(py).get_type().is(object.get_type()) // not of a class of old
    };
    if KNOWN.borrow(py).attrs.get(&attr).is_some_and(is_stand_in) {
        remember(py, attr, object.as_unbound());
    }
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
/// What the constructor of a class has to know. The class is asked once.
pub fn plan(class: &Bound<'_, PyType>) -> PyResult<Arc<Plan>> {
    let (py, address) = (class.py(), class.as_ptr() as usize);
    if let Some((_, plan)) = KNOWN.borrow(py).plans.get(&address) {
        return Ok(Arc::clone(plan));
    }
    let plan = Arc::new(Plan::of(class)?);
    let known = (class.clone().unbind(), Arc::clone(&plan));
    let old = KNOWN.borrow_mut(py).plans.insert(address, known);
    drop(old);
    Ok(plan)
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
    set_attr_class(number, is_type, class);
    number
}
pub fn set_attr_class(definition: u32, is_type: bool, class: &Bound<'_, PyType>) {
    let class = class.clone();
    let old = KNOWN.borrow_mut(class.py()).classes(is_type).insert(definition, class.unbind());
    drop(old);
}
/// Whether Rust declares a type or attribute. Those that Python declares aren't known by name here.
pub fn is_of_rust(definition: u32, is_type: bool) -> bool {
    let (dialect, def) = cx().params_def(definition, is_type);
    params_number(&dialect.name, &def.name, is_type) == Some(definition)
}
/// The number of what Rust declares with this name.
pub fn params_number(dialect: &str, name: &str, is_type: bool) -> Option<u32> {
    if is_type { cx().type_number(dialect, name) } else { cx().attr_number(dialect, name) }
}
/// The class for a type or attribute, if there is one.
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
    /// What Python code raised while Rust was reading a text, and how long the part of the text is
    /// that it is about, if it says so.
    static RAISED: Cell<Option<(PyErr, Option<usize>)>> = const { Cell::new(None) };
    /// Python's context for the text that is being read.
    static READ_FOR: Cell<Option<Py<PyAny>>> = const { Cell::new(None) };
}

/// Reads a text for a context of Python, which classes that read a part of it can ask for.
pub fn reading_for<T>(ctx: Option<Py<PyAny>>, read: impl FnOnce() -> T) -> T {
    let around = READ_FOR.replace(ctx);
    let result = read();
    READ_FOR.set(around);
    result
}
/// Python's context for the text that is being read, if there is one.
pub fn read_for(py: Python<'_>) -> Option<Py<PyAny>> {
    let ctx = READ_FOR.take();
    let found = ctx.as_ref().map(|ctx| ctx.clone_ref(py));
    READ_FOR.set(ctx);
    found
}
/// What Python code raised meanwhile, if it did.
pub fn raised() -> Option<PyErr> {
    RAISED.take().map(|raised| raised.0)
}

/// Keeps an exception until Rust is done with a text. Says what it is about, and the place in the
/// text that Python was given, if it is known.
pub fn keep_raised(py: Python<'_>, error: PyErr) -> (String, Option<usize>) {
    let value = error.value(py);
    let problem = value.getattr("msg").and_then(|text| text.extract::<String>());
    let problem = problem.unwrap_or_else(|_| value.to_string());
    let edge = |name| value.getattr("span")?.getattr(name)?.extract::<usize>();
    let span = edge("start").and_then(|start| Ok(start..edge("end")?)).ok();
    RAISED.set(Some((error, span.as_ref().map(Range::len))));
    (problem, span.map(|span| span.start))
}
/// What is wrong with a text, as Python's exception for it. What Python code raised about something
/// else than the text stays as it is, and gets a note that says where in the text that was.
pub fn parse_error(py: Python<'_>, problems: &[Diagnostic]) -> PyErr {
    let is_about_text =
        |error: &PyErr| PARSE_ERROR.get(py).is_ok_and(|class| error.is_instance(py, class));
    let (cause, length) = match RAISED.take() {
        None => (None, None),
        Some((cause, length)) if is_about_text(&cause) => (Some(cause), length),
        Some((other, _)) => {
            // A syntax can be read in the middle of another one. The innermost place says the most.
            if !other.value(py).hasattr("__notes__").unwrap_or(true) {
                let place = problems.iter().map(|one| one.render(cx())).collect::<String>();
                // An exception without the note is still the right one.
                let _ = other.value(py).call_method1("add_note", (place,));
            }
            return other;
        }
    };
    let error = refusal(py, problems, length).map_or_else(|error| error, PyErr::from_value);
    if cause.is_some() {
        error.set_cause(py, cause);
    }
    error
}
/// The exception for what is wrong with a text. The part of the text that it is about can have a
/// length, or else it is the token there.
pub fn refusal<'py>(
    py: Python<'py>,
    problems: &[Diagnostic],
    length: Option<usize>,
) -> PyResult<Bound<'py, PyAny>> {
    let text = problems.iter().map(|one| one.render(cx())).collect::<String>();
    let first = problems.first().expect("a failure says what is wrong");
    let notes = first.notes.iter().filter_map(|(loc, note)| Some((span(*loc, None)?, note)));
    let about = (span(first.loc, length), &first.message, text, notes.collect::<Vec<_>>());
    READ_ERROR.get(py)?.call1(about)
}

/// The number of a text, and where a part of it begins and ends.
type Span = (u32, usize, usize);

fn span(loc: Loc, length: Option<usize>) -> Option<Span> {
    let (source, start) = loc.in_text()?;
    let end = length.map_or_else(|| token_end(&cx().source(source).text, start), |it| start + it);
    Some((source, start, end))
}

/// A text that was read, by its number: the name of its file, and how long it is.
#[pyfunction]
pub fn about_text(number: u32) -> (&'static str, usize) {
    let source = cx().source(number);
    (&source.name, source.text.len())
}
/// A part of a text that was read.
#[pyfunction]
pub fn part_of_text(py: Python<'_>, number: u32, start: usize, end: usize) -> Bound<'_, PyBytes> {
    let text = cx().source(number).text.as_bytes();
    let end = end.min(text.len());
    PyBytes::new(py, &text[start.min(end)..end])
}

pub static VERIFY_EXCEPTION: FromPython =
    FromPython::new("forklift.utils.exceptions", "VerifyException");
static PARSE_ERROR: FromPython = FromPython::new("forklift.utils.exceptions", "ParseError");
/// Makes a `ParseError`, or a `MultipleSpansParseError` if there are notes.
static READ_ERROR: FromPython = FromPython::new("forklift.parser", "read_error");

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
