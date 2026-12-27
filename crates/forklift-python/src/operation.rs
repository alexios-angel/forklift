//! Handles to operations.

use forklift_ir::body::{Body, OpId, OpRef, Place};
use forklift_ir::data::Attr;
use forklift_ir::location::Loc;
use forklift_ir::text::{PrintOptions, print_op};
use forklift_ir::{context, ids::Id as _};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use crate::block::{Block, Region, Value, values_in};
use crate::data::Attribute;
use crate::module::{Module, Spot, Walk, removed};
use crate::wrong;

/// An operation in a module. There is one such object for each, so `is` tells whether two are the
/// same.
#[pyclass(frozen, module = "forklift")]
pub struct Operation {
    pub spot: Spot,
    /// The operation in the body that its block is in. For a function that is its stub.
    pub id: OpId,
}

impl Operation {
    /// Reads from the body that the operation's place is in.
    pub fn around<T>(&self, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        let alive = |body: &Body| body.is_alive(self.id);
        self.spot
            .read(|_, body| alive(body).then(|| read(body)))?
            .ok_or_else(|| removed("operation"))
    }
    /// Reads what the operation itself has.
    fn read<T>(&self, read: impl FnOnce(&context::Context, OpRef<'_>) -> T) -> PyResult<T> {
        let alive = |body: &Body| body.is_alive(self.id);
        self.spot
            .read(|cx, body| alive(body).then(|| read(cx, body.op(self.id))))?
            .ok_or_else(|| removed("operation"))
    }
    /// Changes what the operation itself has.
    fn change<T>(&self, change: impl FnOnce(&mut Body, OpId) -> T) -> PyResult<T> {
        let alive = |body: &Body| body.is_alive(self.id);
        let result = self.spot.write(|body| {
            if !alive(body) {
                return None;
            }
            Some(match body.child_mut(self.id) {
                Some(child) => {
                    let root = child.root();
                    change(child, root)
                }
                None => change(body, self.id),
            })
        })?;
        result.ok_or_else(|| removed("operation"))
    }
    /// The body that holds the operation's regions.
    fn content(&self, py: Python<'_>) -> PyResult<Spot> {
        let own = self.around(|body| body.child(self.id).is_some())?;
        Ok(if own { self.spot.inside(py, self.id) } else { self.spot.clone_ref(py) })
    }
    fn move_to(&self, other: &Self, place: Place) -> PyResult<()> {
        if self.spot.is(&other.spot) && self.id == other.id {
            return self.around(|_| ());
        }
        let blocks = self.around(|body| body.encloses(self.id, other.id))?;
        let target = other.around(|body| body.block_of(other.id))?;
        if !self.spot.is(&other.spot) {
            return Err(wrong("the operations are in different functions; use insert_copy"));
        }
        if blocks || target.is_none() || self.id.row() == 0 {
            return Err(wrong("the operation can't be moved there"));
        }
        self.spot.write(|body| body.move_op(self.id, place))
    }
    /// Sets both kinds of attributes, each where it belongs.
    fn set(&self, name: &str, value: Option<Attr>) -> PyResult<()> {
        let cx = &*self.spot.cx().0;
        let name = cx.str(name);
        let (named, old) = self.read(|cx, op| {
            let is_named = op
                .def(cx)
                .is_some_and(|def| def.properties.iter().any(|property| property == cx.text(name)));
            let named = op.body.properties(op.id).unwrap_or(Attr::EMPTY);
            let has = cx.entry(named, cx.text(name)).is_some();
            if is_named || has { (true, named) } else { (false, op.body.attrs(op.id)) }
        })?;
        let mut entries = cx.entries(old).to_vec();
        entries.retain(|entry| entry.0 != name);
        entries.extend(value.map(|value| (name, value)));
        let new = cx.dict(entries);
        self.change(|body, op| {
            if named { body.set_properties(op, Some(new)) } else { body.set_attrs(op, new) }
        })
    }
}

#[pymethods]
impl Operation {
    /// The name of its kind, such as `arith.addi`.
    #[getter]
    fn name(&self) -> PyResult<String> {
        self.read(|cx, op| cx.op_name(op.name()).to_owned())
    }
    /// The module that it is in.
    #[getter]
    fn module(&self, py: Python<'_>) -> Py<Module> {
        self.spot.module.clone_ref(py)
    }
    /// Whether it was erased. All else raises `RemovedError` then.
    #[getter]
    fn is_removed(&self) -> bool {
        self.around(|_| ()).is_err()
    }
    /// The values that it uses.
    #[getter]
    fn operands<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let ids = self.read(|_, op| op.operands().collect::<Vec<_>>())?;
        PyTuple::new(py, ids.into_iter().map(|id| self.spot.value(py, id)))
    }
    #[setter]
    fn set_operands(&self, values: Vec<Bound<'_, PyAny>>) -> PyResult<()> {
        let values = values_in(&self.spot, &values)?;
        self.around(|_| ())?;
        self.spot.write(|body| body.set_operands(self.id, &values))
    }
    /// Uses another value for one operand.
    fn set_operand(&self, index: usize, value: Bound<'_, PyAny>) -> PyResult<()> {
        let value = values_in(&self.spot, &[value])?[0];
        if index >= self.around(|body| body.operand_count(self.id))? {
            return Err(wrong(format!("there is no operand {index}")));
        }
        self.spot.write(|body| body.set_operand(self.id, index, value))
    }
    /// The values that it gives.
    #[getter]
    fn results<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let ids = self.read(|_, op| op.results().collect::<Vec<_>>())?;
        PyTuple::new(py, ids.into_iter().map(|id| self.spot.value(py, id)))
    }
    /// The only value that it gives.
    #[getter]
    pub fn result(&self, py: Python<'_>) -> PyResult<Value> {
        let ids = self.read(|_, op| op.results().collect::<Vec<_>>())?;
        match ids[..] {
            [id] => Ok(self.spot.value(py, id)),
            _ => Err(wrong(format!("the operation has {} results, not one", ids.len()))),
        }
    }
    /// The type of its only result.
    #[getter]
    fn r#type(&self, py: Python<'_>) -> PyResult<crate::data::Type> {
        self.result(py)?.r#type()
    }
    /// Its regions.
    #[getter]
    fn regions(&self, py: Python<'_>) -> PyResult<Vec<Region>> {
        let spot = self.content(py)?;
        let ids = self.read(|_, op| op.regions().to_vec())?;
        Ok(ids.into_iter().map(|id| spot.region(py, id)).collect())
    }
    /// The blocks that it can jump to.
    #[getter]
    fn successors(&self, py: Python<'_>) -> PyResult<Vec<Block>> {
        let ids = self.read(|_, op| op.successors().to_vec())?;
        Ok(ids.into_iter().map(|id| self.spot.block(py, id)).collect())
    }
    /// A copy of the attributes that its declaration doesn't name.
    #[getter]
    fn attributes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = self.read(|_, op| op.body.attrs(op.id))?;
        self.spot.cx().show_dict(py, dict)
    }
    #[setter]
    fn set_attributes(&self, given: &Bound<'_, PyDict>) -> PyResult<()> {
        let dict = self.spot.cx().read_dict(given)?;
        self.change(|body, op| body.set_attrs(op, dict))
    }
    /// A copy of the attributes that its declaration names.
    #[getter]
    fn properties<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = self.read(|_, op| op.body.properties(op.id))?;
        self.spot.cx().show_dict(py, dict.unwrap_or(Attr::EMPTY))
    }
    #[setter]
    fn set_properties(&self, given: &Bound<'_, PyDict>) -> PyResult<()> {
        let dict = self.spot.cx().read_dict(given)?;
        self.change(|body, op| body.set_properties(op, Some(dict)))
    }
    /// An attribute, whether its declaration names it or not.
    fn get_attr(&self, name: &str) -> PyResult<Option<Attribute>> {
        let attr = self.read(|cx, op| op.attr(cx, name))?;
        Ok(attr.map(|attr| self.spot.cx().attr(attr)))
    }
    /// Sets an attribute, whether its declaration names it or not.
    fn set_attr(&self, name: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        self.set(name, Some(self.spot.cx().read_attr(value)?))
    }
    /// Takes an attribute away, if it is there.
    fn remove_attr(&self, name: &str) -> PyResult<()> {
        self.set(name, None)
    }
    /// Where it came from.
    #[getter]
    fn location(&self) -> PyResult<Attribute> {
        let loc = self.read(|cx, op| op.loc().to_attr(cx))?;
        Ok(self.spot.cx().attr(loc))
    }
    #[setter]
    fn set_location(&self, given: &Attribute) -> PyResult<()> {
        let cx = self.spot.cx();
        let attr = cx.read_location(given)?;
        self.change(|body, op| body.set_loc(op, Loc::attribute(attr)))?;
        self.spot.write(|body| body.set_loc(self.id, Loc::attribute(attr)))
    }
    /// The block that it is in.
    #[getter]
    fn parent(&self, py: Python<'_>) -> PyResult<Option<Block>> {
        let block = self.around(|body| body.block_of(self.id))?;
        Ok(block.map(|id| self.spot.block(py, id)))
    }
    /// The operation around it.
    #[getter]
    fn parent_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        let parent = self.around(|body| body.parent(self.id))?;
        self.spot.optional_op(py, parent)
    }
    /// The next operation in the block.
    #[getter]
    fn next_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        let next = self.around(|body| body.next(self.id))?;
        self.spot.optional_op(py, next)
    }
    /// The previous operation in the block.
    #[getter]
    fn prev_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        let previous = self.around(|body| body.previous(self.id))?;
        self.spot.optional_op(py, previous)
    }
    /// It and all inside it, each before what it holds. See `Module.walk`.
    #[pyo3(signature = (*names))]
    fn walk(&self, py: Python<'_>, names: Vec<String>) -> PyResult<Walk> {
        self.around(|_| ())?;
        Walk::new(py, &self.spot, self.id, &names)
    }
    /// Takes it out of its block and keeps it, to put it elsewhere in the same function.
    fn detach(&self) -> PyResult<()> {
        self.not_root()?;
        self.spot.write(|body| body.detach(self.id))
    }
    /// Erases it and all inside it. Nothing may use its results.
    fn erase(&self) -> PyResult<()> {
        self.not_root()?;
        if !self.around(|body| body.all_unused(self.id))? {
            return Err(wrong("the results are still used"));
        }
        self.spot.write(|body| body.erase(self.id))
    }
    /// Moves it before another operation of the same function.
    fn move_before(&self, other: &Self) -> PyResult<()> {
        self.move_to(other, Place::Before(other.id))
    }
    /// Moves it after another operation of the same function.
    fn move_after(&self, other: &Self) -> PyResult<()> {
        self.move_to(other, Place::After(other.id))
    }
    /// Its text.
    #[pyo3(signature = (*, generic = false, locations = false))]
    fn to_text(&self, generic: bool, locations: bool) -> PyResult<String> {
        let options = PrintOptions { generic, locations, ..PrintOptions::default() };
        let text = self.read(|cx, op| print_op(cx, op, &options))?;
        Ok(text.trim_end().to_owned())
    }
    fn __str__(&self) -> PyResult<String> {
        self.to_text(false, false)
    }
    fn __repr__(&self) -> String {
        let name = self.name().unwrap_or_else(|_| "that was erased".to_owned());
        format!("<Operation {name}>")
    }
    fn __traverse__(&self, visit: pyo3::PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(&self.spot.module)
    }
}

impl Operation {
    fn not_root(&self) -> PyResult<()> {
        self.around(|_| ())?;
        if self.id.row() == 0 {
            return Err(wrong("this isn't possible for the module itself"));
        }
        Ok(())
    }
}
