//! Modules, and how a handle finds what it stands for.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use forklift_ir::body::{BlockId, Body, OpId, RegionId, ValueId};
use forklift_ir::location::Loc;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;
use forklift_ir::{context, ids::Id as _};
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use pyo3::{PyTraverseError, PyVisit};
use rustc_hash::FxHashMap;

use crate::block::{Block, Region, Value};
use crate::data::{Context, error};
use crate::operation::Operation;
use crate::{RemovedError, wrong};

/// A module and everything in it.
///
/// Any number of threads may read it. A thread that uses it while another one changes it, for
/// instance through a pass, gets an error.
#[pyclass(frozen, module = "forklift")]
pub struct Module {
    pub cx: Context,
    body: RwLock<Body>,
    handles: Mutex<Handles>,
}

/// The handles that were given out. There is one for each operation, so `is` works on them.
#[derive(Default)]
struct Handles {
    ops: FxHashMap<(u32, OpId), Py<Operation>>,
    steps: FxHashMap<(u32, OpId), Arc<Step>>,
}

/// Which body in the tree of bodies is meant; `None` is the module's own. A function has a body of
/// its own, and a stub stands for it in the body around it.
type Path = Option<Arc<Step>>;

pub struct Step {
    up: Path,
    stub: OpId,
    /// Differs for every path in a module, and is never 0.
    number: u32,
}

fn path_number(path: &Path) -> u32 {
    path.as_ref().map_or(0, |step| step.number)
}

fn body_at<'a>(root: &'a Body, path: &Path) -> Option<&'a Body> {
    let Some(step) = path else { return Some(root) };
    let outer = body_at(root, &step.up)?;
    outer.is_alive(step.stub).then(|| outer.child(step.stub))?
}

fn body_at_mut<'a>(root: &'a mut Body, path: &Path) -> Option<&'a mut Body> {
    let Some(step) = path else { return Some(root) };
    let outer = body_at_mut(root, &step.up)?;
    if outer.is_alive(step.stub) { outer.child_mut(step.stub) } else { None }
}

pub fn removed(what: &str) -> PyErr {
    RemovedError::new_err(format!("this {what} was erased from its module"))
}

/// A body in a module. Every handle has one.
pub struct Spot {
    pub module: Py<Module>,
    path: Path,
}

impl Spot {
    pub fn clone_ref(&self, py: Python<'_>) -> Self {
        Self { module: self.module.clone_ref(py), path: self.path.clone() }
    }
    pub fn is(&self, other: &Self) -> bool {
        self.module.is(&other.module) && path_number(&self.path) == path_number(&other.path)
    }
    /// A number that differs between the bodies of a module.
    pub fn number(&self) -> u32 {
        path_number(&self.path)
    }
    pub fn cx(&self) -> &Context {
        &self.module.get().cx
    }
    /// Reads from the body. No handles can be made meanwhile, so the function gives ids.
    pub fn read<T>(&self, read: impl FnOnce(&context::Context, &Body) -> T) -> PyResult<T> {
        let module = self.module.get();
        let root = module.body.try_read().map_err(|_| in_use())?;
        let body = body_at(&root, &self.path).ok_or_else(|| removed("function"))?;
        Ok(read(&module.cx.0, body))
    }
    /// Changes the body.
    pub fn write<T>(&self, write: impl FnOnce(&mut Body) -> T) -> PyResult<T> {
        let mut root = self.module.get().body.try_write().map_err(|_| in_use())?;
        let body = body_at_mut(&mut root, &self.path).ok_or_else(|| removed("function"))?;
        Ok(write(body))
    }
    /// The body that a stub in this one stands for.
    pub fn inside(&self, py: Python<'_>, stub: OpId) -> Self {
        let mut handles = self.module.get().handles();
        let number = u32::try_from(handles.steps.len() + 1).expect("fewer bodies than operations");
        let step = handles
            .steps
            .entry((self.number(), stub))
            .or_insert_with(|| Arc::new(Step { up: self.path.clone(), stub, number }));
        Self { module: self.module.clone_ref(py), path: Some(Arc::clone(step)) }
    }
    /// The handle of an operation. The root of a body is known by the stub that stands for it.
    pub fn op(&self, py: Python<'_>, id: OpId) -> PyResult<Py<Operation>> {
        if let Some(step) = self.path.as_ref().filter(|_| id.row() == 0) {
            let outer = Self { module: self.module.clone_ref(py), path: step.up.clone() };
            return outer.op(py, step.stub);
        }
        let module = self.module.get();
        let key = (self.number(), id);
        if let Some(handle) = module.handles().ops.get(&key) {
            return Ok(handle.clone_ref(py));
        }
        let new = Py::new(py, Operation { spot: self.clone_ref(py), id })?;
        // Another thread may have been faster.
        Ok(module.handles().ops.entry(key).or_insert(new).clone_ref(py))
    }
    pub fn optional_op(&self, py: Python<'_>, id: Option<OpId>) -> PyResult<Option<Py<Operation>>> {
        id.map(|id| self.op(py, id)).transpose()
    }
    pub fn block(&self, py: Python<'_>, id: BlockId) -> Block {
        Block { spot: self.clone_ref(py), id }
    }
    pub fn region(&self, py: Python<'_>, id: RegionId) -> Region {
        Region { spot: self.clone_ref(py), id }
    }
    pub fn value(&self, py: Python<'_>, id: ValueId) -> Value {
        Value { spot: self.clone_ref(py), id }
    }
}

fn in_use() -> PyErr {
    PyRuntimeError::new_err("the module is in use by another thread or a running pass")
}

impl Module {
    fn from_body(cx: Context, body: Body) -> Self {
        Self { cx, body: RwLock::new(body), handles: Mutex::default() }
    }
    fn handles(&self) -> std::sync::MutexGuard<'_, Handles> {
        // The tables are right after each step, so a panic elsewhere does them no harm.
        self.handles.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn read<T: Send>(
        &self,
        py: Python<'_>,
        read: impl FnOnce(&context::Context, &Body) -> T + Send,
    ) -> PyResult<T> {
        let body = self.body.try_read().map_err(|_| in_use())?;
        let (cx, body) = (&*self.cx.0, &*body);
        Ok(py.detach(|| read(cx, body)))
    }
}

fn root(module: Py<Module>) -> Spot {
    Spot { module, path: None }
}

#[pymethods]
impl Module {
    /// An empty module.
    #[new]
    #[pyo3(signature = (*, context = None))]
    fn new(context: Option<&Bound<'_, Context>>) -> Self {
        let cx = context.map_or_else(|| Context::new(false), |cx| cx.get().clone());
        let mut body = Body::new(cx.0.name("builtin.module"), Loc::UNKNOWN, 1);
        body.append_block(body.regions(body.root())[0]);
        Self::from_body(cx, body)
    }
    /// Reads a module from text and checks it.
    #[staticmethod]
    #[pyo3(signature = (text, *, name = "<string>", context = None, allow_unregistered = false))]
    fn from_text(
        py: Python<'_>,
        text: &str,
        name: &str,
        context: Option<&Bound<'_, Context>>,
        allow_unregistered: bool,
    ) -> PyResult<Self> {
        let cx = context.map_or_else(|| Context::new(allow_unregistered), |cx| cx.get().clone());
        let result = py.detach(|| {
            let source = cx.0.add_source(name, text);
            parse(&cx.0, source, 0..text.len())
        });
        let body = result.map_err(|errors| {
            wrong(errors.iter().map(|error| error.render(&cx.0)).collect::<String>())
        })?;
        let module = Self::from_body(cx, body);
        module.verify(py)?;
        Ok(module)
    }
    /// Reads a module from a file and checks it.
    #[staticmethod]
    #[pyo3(signature = (path, *, context = None, allow_unregistered = false))]
    fn from_file(
        py: Python<'_>,
        path: PathBuf,
        context: Option<&Bound<'_, Context>>,
        allow_unregistered: bool,
    ) -> PyResult<Self> {
        let bytes = std::fs::read(&path)?;
        let text = String::from_utf8(bytes)?;
        Self::from_text(py, &text, &path.display().to_string(), context, allow_unregistered)
    }
    /// The dialects in use, and what modules share.
    #[getter]
    fn context(&self) -> Context {
        self.cx.clone()
    }
    /// The operation that holds all others.
    #[getter]
    fn op(slf: Py<Self>, py: Python<'_>) -> PyResult<Py<Operation>> {
        root(slf).op(py, OpId::new(0))
    }
    /// The module's only region.
    #[getter]
    fn body(slf: Py<Self>, py: Python<'_>) -> PyResult<Region> {
        let spot = root(slf);
        let region = spot.read(|_, body| body.regions(body.root())[0])?;
        Ok(spot.region(py, region))
    }
    /// The operations directly in the module.
    #[getter]
    fn ops(slf: Py<Self>, py: Python<'_>) -> PyResult<Vec<Py<Operation>>> {
        let region = Self::body(slf, py)?;
        region.ops(py)
    }
    /// The module's operation and all inside it, each before what it holds. With names, only those
    /// of these kinds.
    ///
    /// The list is made now. An operation that is erased before its turn is left out, and one that
    /// is added later isn't visited.
    #[pyo3(signature = (*names))]
    fn walk(slf: Py<Self>, py: Python<'_>, names: Vec<String>) -> PyResult<Walk> {
        Walk::new(py, &root(slf), OpId::new(0), &names)
    }
    /// How many operations there are of each kind.
    fn count<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let counts = self.read(py, |cx, body| {
            let mut counts = std::collections::BTreeMap::new();
            count(body, &mut counts);
            let names =
                counts.into_iter().map(|(name, count)| (cx.op_name(name).to_owned(), count));
            names.collect::<Vec<_>>()
        })?;
        let out = PyDict::new(py);
        for (name, count) in counts {
            out.set_item(name, count)?;
        }
        Ok(out)
    }
    /// Checks that the module is well formed.
    fn verify(&self, py: Python<'_>) -> PyResult<()> {
        let result = self.read(py, |cx, body| verify(cx, body.op(body.root())))?;
        result.map_err(|problem| error(&self.cx.0, &problem))
    }
    /// The module's text.
    #[pyo3(signature = (*, generic = false, locations = false))]
    fn to_text(&self, py: Python<'_>, generic: bool, locations: bool) -> PyResult<String> {
        let options = PrintOptions { generic, locations, ..PrintOptions::default() };
        self.read(py, |cx, body| print_op(cx, body.op(body.root()), &options))
    }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        self.to_text(py, false, false)
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        // Python must not wait here. What isn't visited is only kept longer.
        let Ok(handles) = self.handles.try_lock() else { return Ok(()) };
        handles.ops.values().try_for_each(|handle| visit.call(handle))
    }
    fn __clear__(&self) {
        let ops = std::mem::take(&mut self.handles().ops);
        drop(ops);
    }
}

fn count(body: &Body, counts: &mut std::collections::BTreeMap<forklift_ir::data::OpName, usize>) {
    *counts.entry(body.name(body.root())).or_default() += 1;
    for region in body.regions(body.root()) {
        for op in body.ops_inside(*region) {
            match body.child(op) {
                Some(child) => count(child, counts),
                None => *counts.entry(body.name(op)).or_default() += 1,
            }
        }
    }
}

/// Goes through operations that were listed when it was made.
#[pyclass(module = "forklift")]
pub struct Walk {
    /// Each body with its operations, the last first.
    ops: Vec<(Spot, OpId)>,
}

impl Walk {
    /// Lists an operation and all inside it.
    pub fn new(py: Python<'_>, spot: &Spot, op: OpId, names: &[String]) -> PyResult<Self> {
        let names: Vec<_> = names.iter().map(|name| spot.cx().0.name(name)).collect();
        let mut ops = Vec::new();
        list(py, spot, op, &names, &mut ops)?;
        ops.reverse();
        Ok(Self { ops })
    }
}

fn list(
    py: Python<'_>,
    spot: &Spot,
    op: OpId,
    names: &[forklift_ir::data::OpName],
    found: &mut Vec<(Spot, OpId)>,
) -> PyResult<()> {
    let ops = spot.read(|_, body| {
        let mut ops = vec![op];
        if body.child(op).is_none() {
            ops.extend(body.regions(op).iter().flat_map(|&region| body.ops_inside(region)));
        }
        let about = |op: OpId| (op, body.name(op), body.child(op).map(Body::root));
        ops.into_iter().map(about).collect::<Vec<_>>()
    })?;
    for (op, name, child) in ops {
        if names.is_empty() || names.contains(&name) {
            found.push((spot.clone_ref(py), op));
        }
        let Some(root) = child else { continue };
        let inside = spot.inside(py, op);
        let before = found.len();
        list(py, &inside, root, names, found)?;
        // The root of a body is the same operation as its stub.
        if found.get(before).is_some_and(|(spot, op)| spot.is(&inside) && *op == root) {
            found.remove(before);
        }
    }
    Ok(())
}

#[pymethods]
impl Walk {
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        while let Some((spot, op)) = self.ops.pop() {
            match spot.read(|_, body| body.is_alive(op)) {
                Ok(true) => return spot.op(py, op).map(Some),
                Err(problem) if !problem.is_instance_of::<RemovedError>(py) => return Err(problem),
                _ => {}
            }
        }
        Ok(None)
    }
}
