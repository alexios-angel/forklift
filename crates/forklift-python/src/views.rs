//! The parts of an operation that look like lists and dictionaries, and walks through operations.

use forklift_ir::body::Body;
use forklift_ir::data::Attr;
use pyo3::exceptions::{PyIndexError, PyKeyError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyInt, PyIterator, PyTuple};
use pyo3::{PyTraverseError, PyVisit};
use smallvec::SmallVec;

use crate::ErasedError;
use crate::attribute::{read_attr, show_attr};
use crate::block::Block;
use crate::operation::{Operation, SSA_VALUES, read_dict};
use crate::region::Region;
use crate::state::cx;
use crate::value::{read_value, set_operand};

// ---- Operands -----------------------------------------------------------------------------------

/// The operands of an operation. Setting one changes the operation.
#[pyclass(frozen, module = "forklift.ir")]
pub struct OpOperands {
    pub op: Py<Operation>,
}

impl OpOperands {
    fn all<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let values = |body: &Body, id| body.operands(id).collect::<SmallVec<[_; 4]>>();
        PyTuple::new(py, self.op.get().home.find_all(py, values)?)
    }
}

/// The place that an index in Python means, which counts from the end if it is negative.
fn place(index: isize, count: usize) -> Option<usize> {
    let at = if index < 0 { index + count as isize } else { index };
    usize::try_from(at).ok().filter(|&at| at < count)
}

fn out_of_range() -> PyErr {
    PyIndexError::new_err("operand index out of range")
}

#[pymethods]
impl OpOperands {
    #[new]
    fn new(op: Py<Operation>) -> Self {
        Self { op }
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.op)
    }
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        self.op.get().home.read(py, Body::operand_count)
    }
    fn __getitem__(&self, py: Python<'_>, index: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        if !index.is_instance_of::<PyInt>() {
            let part = self.all(py)?.as_any().get_item(index)?;
            return Ok(SSA_VALUES.get(py)?.call1((part,))?.unbind());
        }
        let index = index.extract()?;
        let value =
            self.op.get().home.find(py, |body, id| {
                Some(body.operand(id, place(index, body.operand_count(id))?))
            })?;
        Ok(value.ok_or_else(out_of_range)?.into_any())
    }
    fn __setitem__(&self, py: Python<'_>, index: isize, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let index = place(index, self.__len__(py)?).ok_or_else(out_of_range)?;
        set_operand(py, self.op.get(), index, read_value(value)?.get())
    }
    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        self.all(py)?.try_iter()
    }
    fn __reversed__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        self.all(py)?
            .as_any()
            .get_item(pyo3::types::PySlice::new(py, isize::MAX, isize::MIN, -1))?
            .try_iter()
    }
    fn __contains__(&self, py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<bool> {
        self.all(py)?.contains(value)
    }
    /// The first place where a value is.
    fn index(&self, py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<usize> {
        self.all(py)?.index(value)
    }
    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other) = other.cast::<Self>() else { return Ok(false) };
        self.all(py)?.eq(other.get().all(py)?)
    }
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        self.all(py)?.hash()
    }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!("OpOperands({})", self.all(py)?.repr()?))
    }
}

// ---- Attributes ---------------------------------------------------------------------------------

/// The attributes of an operation by name. It behaves as a dictionary, and changing it changes the
/// operation.
#[pyclass(frozen, mapping, module = "forklift.ir")]
pub struct AttributeMap {
    pub op: Py<Operation>,
    pub properties: bool,
}

impl AttributeMap {
    fn numbers(&self, py: Python<'_>) -> PyResult<Attr> {
        self.op.get().home.read(py, |body, id| match self.properties {
            true => body.properties(id).unwrap_or(Attr::EMPTY),
            false => body.attrs(id),
        })
    }
    fn write(&self, py: Python<'_>, new: Attr) -> PyResult<()> {
        self.op.get().home.write(py, |body, id| match self.properties {
            true => body.set_properties(id, Some(new).filter(|&all| all != Attr::EMPTY)),
            false => body.set_attrs(id, new),
        })
    }
    /// What it holds now, as Python's own dictionary.
    fn dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for &(name, value) in cx().entries(self.numbers(py)?) {
            dict.set_item(cx().text(name), show_attr(py, value)?)?;
        }
        Ok(dict)
    }
    /// Lets a method of a dictionary change a copy, and keeps the result.
    fn change<'py>(
        &self,
        py: Python<'py>,
        method: &str,
        args: &Bound<'py, PyTuple>,
        named: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let dict = self.dict(py)?;
        let result = dict.call_method(method, args, named)?;
        self.write(py, read_dict(dict.as_any())?)?;
        Ok(result)
    }
}

#[pymethods]
impl AttributeMap {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.op)
    }
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        Ok(cx().entries(self.numbers(py)?).len())
    }
    fn __contains__(&self, py: Python<'_>, name: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(name) = name.extract::<String>() else { return Ok(false) };
        Ok(cx().entry(self.numbers(py)?, &name).is_some())
    }
    fn __getitem__(&self, py: Python<'_>, name: String) -> PyResult<Py<PyAny>> {
        let value = cx().entry(self.numbers(py)?, &name);
        show_attr(py, value.ok_or_else(|| PyKeyError::new_err(name))?)
    }
    /// The attribute with this name, or something else if there is none.
    #[pyo3(signature = (name, default = None))]
    fn get(&self, py: Python<'_>, name: &str, default: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        match cx().entry(self.numbers(py)?, name) {
            Some(value) => show_attr(py, value),
            None => Ok(default.unwrap_or_else(|| py.None())),
        }
    }
    fn __setitem__(&self, py: Python<'_>, name: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let (name, value) = (cx().str(name), read_attr(value)?);
        let mut entries = cx().entries(self.numbers(py)?).to_vec();
        entries.retain(|entry| entry.0 != name);
        entries.push((name, value));
        self.write(py, cx().dict(entries))
    }
    fn __delitem__(&self, py: Python<'_>, name: String) -> PyResult<()> {
        let mut entries = cx().entries(self.numbers(py)?).to_vec();
        let before = entries.len();
        entries.retain(|entry| cx().text(entry.0) != name);
        if entries.len() == before {
            return Err(PyKeyError::new_err(name));
        }
        self.write(py, cx().dict(entries))
    }
    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        self.dict(py)?.try_iter()
    }
    /// The names.
    fn keys<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.dict(py)?.call_method0("keys")
    }
    /// The attributes.
    fn values<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.dict(py)?.call_method0("values")
    }
    /// The names with their attributes.
    fn items<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.dict(py)?.call_method0("items")
    }
    /// A dictionary of its own.
    fn copy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.dict(py)
    }
    fn __or__<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.dict(py)?.call_method1("__or__", (as_dict(other)?,))
    }
    fn __ror__<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.dict(py)?.call_method1("__ror__", (as_dict(other)?,))
    }
    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        self.dict(py)?.eq(as_dict(other)?)
    }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(self.dict(py)?.repr()?.to_string())
    }
    /// Takes an attribute away and gives it.
    #[pyo3(signature = (*args))]
    fn pop<'py>(&self, py: Python<'py>, args: &Bound<'py, PyTuple>) -> PyResult<Bound<'py, PyAny>> {
        self.change(py, "pop", args, None)
    }
    /// Gives an attribute, and sets it first if there is none.
    #[pyo3(signature = (*args))]
    fn setdefault<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, PyTuple>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.change(py, "setdefault", args, None)
    }
    /// Sets many attributes.
    #[pyo3(signature = (*args, **named))]
    fn update<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, PyTuple>,
        named: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<()> {
        self.change(py, "update", args, named).map(drop)
    }
    /// Takes all attributes away.
    fn clear(&self, py: Python<'_>) -> PyResult<()> {
        self.write(py, Attr::EMPTY)
    }
}

/// The dictionary behind a view of attributes, and anything else itself.
fn as_dict<'py>(given: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    match given.cast::<AttributeMap>() {
        Ok(map) => Ok(map.get().dict(given.py())?.into_any()),
        Err(_) => Ok(given.clone()),
    }
}

// ---- Walking ------------------------------------------------------------------------------------

/// Goes through the operations of a block. The next one is found before one is given, so that one
/// can be moved or erased in the loop. Erasing the one after it is an error.
#[pyclass(module = "forklift._native")]
pub struct Siblings {
    next: Option<Py<Operation>>,
    reverse: bool,
}

impl Siblings {
    fn step(&mut self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        let Some(op) = self.next.take() else { return Ok(None) };
        let this = op.get();
        let next = if self.reverse { this.prev_op(py) } else { this.next_op(py) };
        self.next = next.map_err(|error| match this.is_erased(py) {
            true => ErasedError::new_err("the operation that comes next in a loop was erased"),
            false => error,
        })?;
        Ok(Some(op))
    }
}

#[pymethods]
impl Siblings {
    #[new]
    fn new(first: Option<Py<Operation>>, reverse: bool) -> Self {
        Self { next: first, reverse }
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.next)
    }
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        self.step(py)
    }
}

/// Where a walk is, from the outside inward.
enum Level {
    Ops(Siblings),
    /// The operation whose regions were done before it.
    Give(Py<Operation>),
    /// An operation and how many of its regions were begun.
    Inside(Py<Operation>, usize),
    Blocks(Option<Py<Block>>),
}

/// Goes through operations and all inside them, each before what it holds or after it.
#[pyclass(module = "forklift._native")]
pub struct Walk {
    levels: Vec<Level>,
    reverse: bool,
    region_first: bool,
}

impl Walk {
    fn enter_block(&mut self, py: Python<'_>, block: &Block) -> PyResult<()> {
        let first = if self.reverse { block.last_op(py)? } else { block.first_op(py)? };
        self.levels.push(Level::Ops(Siblings { next: first, reverse: self.reverse }));
        Ok(())
    }
    fn enter_region(&mut self, py: Python<'_>, region: &Region) -> PyResult<()> {
        let first = if self.reverse { region.last_block(py)? } else { region.first_block(py)? };
        self.levels.push(Level::Blocks(first));
        Ok(())
    }
    /// Remembers to go into an operation, and gives it if that comes first.
    fn enter_op(&mut self, py: Python<'_>, op: Py<Operation>) -> Option<Py<Operation>> {
        if self.region_first {
            self.levels.push(Level::Give(op.clone_ref(py)));
            self.levels.push(Level::Inside(op, 0));
            return None;
        }
        self.levels.push(Level::Inside(op.clone_ref(py), 0));
        Some(op)
    }
    fn step(&mut self, py: Python<'_>, level: Level) -> PyResult<Option<Py<Operation>>> {
        match level {
            Level::Ops(mut ops) => {
                let Some(op) = ops.step(py)? else { return Ok(None) };
                self.levels.push(Level::Ops(ops));
                Ok(self.enter_op(py, op))
            }
            Level::Give(op) => Ok(Some(op)),
            Level::Inside(op, begun) => match op.get().region_at(py, begun, self.reverse) {
                Ok(Some(region)) => {
                    self.levels.push(Level::Inside(op, begun + 1));
                    self.enter_region(py, region.get())?;
                    Ok(None)
                }
                Ok(None) => Ok(None),
                // The loop may erase what it was given.
                Err(_) if op.get().is_erased(py) => Ok(None),
                Err(error) => Err(error),
            },
            Level::Blocks(None) => Ok(None),
            Level::Blocks(Some(block)) => {
                let this = block.get();
                let next = if self.reverse { this.prev_block(py)? } else { this.next_block(py)? };
                self.levels.push(Level::Blocks(next));
                self.enter_block(py, this)?;
                Ok(None)
            }
        }
    }
}

#[pymethods]
impl Walk {
    #[new]
    fn new(start: &Bound<'_, PyAny>, reverse: bool, region_first: bool) -> PyResult<Self> {
        let py = start.py();
        let mut walk = Self { levels: Vec::new(), reverse, region_first };
        if let Ok(op) = start.cast::<Operation>() {
            walk.levels.push(Level::Ops(Siblings { next: None, reverse }));
            op.get().home.get(py)?; // It fails if the operation was erased.
            let first = walk.enter_op(py, op.clone().unbind());
            // It is given by the first step like any other.
            walk.levels.extend(first.map(Level::Give));
        } else if let Ok(block) = start.cast::<Block>() {
            walk.enter_block(py, block.get())?;
        } else {
            walk.enter_region(py, start.cast::<Region>()?.get())?;
        }
        Ok(walk)
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.levels.iter().try_for_each(|level| match level {
            Level::Ops(ops) => visit.call(&ops.next),
            Level::Give(op) | Level::Inside(op, _) => visit.call(op),
            Level::Blocks(block) => visit.call(block),
        })
    }
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }
    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        while let Some(level) = self.levels.pop() {
            if let Some(op) = self.step(py, level)? {
                return Ok(Some(op));
            }
        }
        Ok(None)
    }
}
