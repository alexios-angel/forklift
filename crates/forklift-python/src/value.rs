//! Values, and where they are used.

use forklift_ir::body::{Body, OpId, Shift, Source, ValueId};
use forklift_ir::location::Loc;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyTuple, PyType};
use pyo3::{IntoPyObjectExt as _, PyTraverseError, PyVisit};

use crate::arena::{Arena, Handles, Home, Row, Table, erased, join};
use crate::attribute::{read_attr, read_type, show_attr, show_type};
use crate::block::{Block, replace_with_erased, still_used};
use crate::names;
use crate::operation::Operation;
use crate::state::{FromPython, cx};

static ISA: FromPython = FromPython::new("forklift.utils.hints", "isa");
pub static ERASED_KIND: &str = "builtin.erased";

/// A value: a result of an operation or an argument of a block.
#[pyclass(frozen, subclass, module = "forklift.ir")]
pub struct SSAValue {
    pub home: Home<ValueId>,
}

/// A value that an operation gives.
#[pyclass(frozen, extends = SSAValue, subclass, module = "forklift.ir")]
pub struct OpResult;

/// A value that a block is given.
#[pyclass(frozen, extends = SSAValue, module = "forklift.ir")]
pub struct BlockArgument;

/// Stands for a value whose operation was erased while others still used it.
#[pyclass(frozen, extends = OpResult, module = "forklift.ir")]
pub struct ErasedSSAValue;

impl Row for ValueId {
    type Handle = SSAValue;
    const WHAT: &'static str = "value";
    fn is_alive(self, body: &Body) -> bool {
        match body.source(self) {
            Source::Op(op) => body.is_alive(op),
            Source::Block(block) => {
                body.is_block_alive(block) && body.args(block).get(body.index(self)) == Some(&self)
            }
        }
    }
    fn moved(self, by: Shift) -> Self {
        by.value(self)
    }
    fn table(handles: &Handles) -> &Table<Self> {
        &handles.values
    }
    fn home(handle: &SSAValue) -> &Home<Self> {
        &handle.home
    }
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<SSAValue>> {
        let maker = arena.get().read(py, |body| body.maker(self).map(|op| body.name(op)))?;
        let base =
            PyClassInitializer::from(SSAValue { home: Home::new(arena.clone_ref(py), self) });
        let result = |base: PyClassInitializer<SSAValue>| base.add_subclass(OpResult);
        Ok(match maker {
            None => Bound::new(py, base.add_subclass(BlockArgument))?.into_super().unbind(),
            Some(name) if cx().op_name(name) == ERASED_KIND => {
                let erased = Bound::new(py, result(base).add_subclass(ErasedSSAValue))?;
                erased.into_super().into_super().unbind()
            }
            Some(_) => Bound::new(py, result(base))?.into_super().unbind(),
        })
    }
}

/// The value that something stands for: itself, the only result of an operation, or what is used.
pub fn read_value(given: &Bound<'_, PyAny>) -> PyResult<Py<SSAValue>> {
    if let Ok(value) = given.cast::<SSAValue>() {
        return Ok(value.clone().unbind());
    }
    let py = given.py();
    if let Ok(op) = given.cast::<Operation>() {
        let only = |body: &Body, id| (body.result_count(id) == 1).then(|| body.result(id, 0));
        let message = "SSAValue.get: expected operation with a single result.";
        return op.get().home.find(py, only)?.ok_or_else(|| PyValueError::new_err(message));
    }
    match given.cast::<Use>() {
        Ok(one) => one.get().operand(py),
        Err(_) => Err(PyTypeError::new_err(format!("{} isn't a value", given.get_type()))),
    }
}

impl SSAValue {
    /// The operations that use it, with the index of the operand, the newest first.
    fn all_uses(&self, py: Python<'_>) -> PyResult<Vec<Use>> {
        let mut indices = Vec::new();
        let ops = self.home.find_all(py, |body, id| {
            let uses = body.uses(id);
            uses.map(|(op, index)| (indices.push(index), op).1).collect::<Vec<_>>()
        })?;
        let uses = ops.into_iter().zip(indices);
        Ok(uses.map(|(op, index)| Use { op, index, is_block: false }).collect())
    }
    fn hint(&self, py: Python<'_>) -> PyResult<Option<forklift_ir::data::Str>> {
        self.home.read(py, Body::value_name)
    }
    /// Gives its name to a value without one that takes its place.
    fn hand_on_name(&self, py: Python<'_>, to: &Self) -> PyResult<()> {
        match (self.hint(py)?, to.hint(py)?) {
            (Some(name), None) => to.home.write(py, |body, id| body.set_value_name(id, Some(name))),
            _ => Ok(()),
        }
    }
    fn show(&self, py: Python<'_>, class: &str, of: &str) -> PyResult<String> {
        let index = self.home.read(py, Body::index)?;
        let ty = self.r#type(py)?.bind(py).str()?.to_string();
        let (hint, uses) = (self.name_hint(py)?, self.all_uses(py)?.len());
        Ok(format!("<{class}[{ty}] name_hint: '{hint}', index: {index},{of} uses: {uses}>"))
    }
}

#[pymethods]
impl SSAValue {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.home.traverse(&visit)
    }
    #[classmethod]
    fn __class_getitem__(
        class: &Bound<'_, PyType>,
        item: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        crate::alias(class, item)
    }
    /// Its type.
    #[getter]
    pub fn r#type(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        show_type(py, self.home.read(py, Body::type_of)?)
    }
    /// Changes its type.
    fn _set_type(&self, py: Python<'_>, new: &Bound<'_, PyAny>) -> PyResult<()> {
        let new = read_type(new)?;
        self.home.write(py, |body, id| body.set_type(id, new))
    }
    /// The operation or the block that gives it.
    #[getter]
    pub fn owner(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self.home.read(py, Body::source)? {
            Source::Op(op) => self.home.find(py, |_, _| Some(op))?.into_py_any(py),
            Source::Block(block) => self.home.find(py, |_, _| Some(block))?.into_py_any(py),
        }
    }
    /// Its place among the results or arguments.
    #[getter]
    fn index(&self, py: Python<'_>) -> PyResult<usize> {
        self.home.read(py, Body::index)
    }

    /// The value that something stands for: itself, the only result of an operation, or what is
    /// used.
    #[staticmethod]
    #[pyo3(signature = (arg, *, r#type = None))]
    fn get(arg: &Bound<'_, PyAny>, r#type: Option<&Bound<'_, PyAny>>) -> PyResult<Py<Self>> {
        let py = arg.py();
        let value = read_value(arg)?;
        let Some(wanted) = r#type else { return Ok(value) };
        let ty = value.get().r#type(py)?;
        if ISA.get(py)?.call1((&ty, wanted))?.is_truthy()? {
            return Ok(value);
        }
        let ty = ty.bind(py).str()?;
        let message = format!("SSAValue.get: Expected {wanted} but got SSAValue with type {ty}.");
        Err(PyValueError::new_err(message))
    }

    // ---- Uses -----------------------------------------------------------------------------------

    /// The operands that it is used as, the newest first.
    #[getter]
    fn uses(slf: &Bound<'_, Self>) -> Uses {
        Uses(slf.clone().unbind().into_any())
    }
    /// The newest use.
    #[getter]
    fn first_use(&self, py: Python<'_>) -> PyResult<Option<Use>> {
        let mut index = 0;
        let op = self.home.find(py, |body, id| {
            let (op, at) = body.uses(id).next()?;
            index = at;
            Some(op)
        })?;
        Ok(op.map(|op| Use { op, index, is_block: false }))
    }
    /// Whether exactly one operand is this value.
    fn has_one_use(&self, py: Python<'_>) -> PyResult<bool> {
        self.home.read(py, Body::has_one_use)
    }
    /// Whether two or more operands are this value.
    fn has_more_than_one_use(&self, py: Python<'_>) -> PyResult<bool> {
        self.home.read(py, |body, id| !body.is_unused(id) && !body.has_one_use(id))
    }
    /// The only use, if there is exactly one.
    fn get_unique_use(&self, py: Python<'_>) -> PyResult<Option<Use>> {
        if self.has_one_use(py)? { self.first_use(py) } else { Ok(None) }
    }
    /// The operation of the only use, if there is exactly one.
    fn get_user_of_unique_use(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        Ok(self.get_unique_use(py)?.map(|one| one.op))
    }
    /// Uses another value wherever this one is used.
    pub fn replace_all_uses_with(slf: &Bound<'_, Self>, value: &Bound<'_, Self>) -> PyResult<()> {
        if slf.is(value) {
            return Ok(());
        }
        let py = slf.py();
        let (this, other) = (slf.get(), value.get());
        join(py, &this.home.get(py)?.0, &other.home.get(py)?.0)?;
        let (_, new) = other.home.get(py)?;
        this.home.write(py, |body, old| body.replace_uses(old, new))?;
        this.hand_on_name(py, other)
    }
    /// Uses another value for this one in the uses that the function accepts.
    fn replace_uses_with_if(
        &self,
        py: Python<'_>,
        value: &Bound<'_, Self>,
        predicate: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        for one in self.all_uses(py)? {
            let (op, index) = (one.op.clone_ref(py), one.index);
            if predicate.call1((one,))?.is_truthy()? {
                set_operand(py, op.get(), index, value.get())?;
            }
        }
        self.hand_on_name(py, value.get())
    }
    /// Says that the value is gone. What still uses it can't be right after that.
    #[pyo3(signature = (safe_erase = true))]
    fn erase(slf: &Bound<'_, Self>, safe_erase: bool) -> PyResult<()> {
        let (py, this) = (slf.py(), slf.get());
        if this.home.read(py, Body::is_unused)? {
            return Ok(());
        }
        if safe_erase {
            return Err(still_used(&this.owner(py)?.bind(py).str()?.to_string()));
        }
        this.home.write(py, replace_with_erased)
    }

    // ---- Names ----------------------------------------------------------------------------------

    /// The name that it should have in a text, or an empty one.
    #[getter]
    fn name_hint(&self, py: Python<'_>) -> PyResult<&'static str> {
        Ok(self.hint(py)?.map_or("", |name| cx().text(name)))
    }
    #[setter]
    fn set_name_hint(&self, py: Python<'_>, name: Option<&str>) -> PyResult<()> {
        let name = names::checked(py, name, "SSAValue", Self::is_default_name_spelling)?;
        self.home.write(py, |body, id| body.set_value_name(id, name))
    }
    /// Whether a value without a name could be written so.
    #[staticmethod]
    fn is_default_name_spelling(name_spelling: &str) -> bool {
        !name_spelling.is_empty() && name_spelling.bytes().all(|b| b.is_ascii_digit())
    }
    /// Whether a text can have it as a name.
    #[staticmethod]
    fn is_valid_name_spelling(name_spelling: &str) -> bool {
        names::is_spelling(name_spelling)
    }
    /// Whether a value can have it as its name.
    #[staticmethod]
    fn is_valid_name_hint(name_hint: &str) -> bool {
        names::is_hint(name_hint, Self::is_default_name_spelling)
    }
    /// Fails if a value can't have it as its name.
    #[staticmethod]
    fn validate_name_hint(py: Python<'_>, name_hint: &str) -> PyResult<()> {
        names::checked(py, Some(name_hint), "SSAValue", Self::is_default_name_spelling).map(drop)
    }
    /// The part of a name in a text that a value can have as its name.
    #[staticmethod]
    fn extract_valid_name_hint<'a>(
        py: Python<'_>,
        name_spelling: Option<&'a str>,
    ) -> PyResult<Option<&'a str>> {
        names::maybe_hint(py, name_spelling, Self::is_default_name_spelling)
    }
    /// An older name of `is_valid_name_spelling`.
    #[staticmethod]
    fn is_valid_name(py: Python<'_>, name: &str) -> PyResult<bool> {
        names::warn(py, c"Please use is_valid_name_spelling(name_spelling)")?;
        Ok(names::is_spelling(name))
    }
    /// An older name of `extract_valid_name_hint`.
    #[staticmethod]
    fn extract_valid_name<'a>(py: Python<'_>, name: Option<&'a str>) -> PyResult<Option<&'a str>> {
        names::warn(py, c"Please use extract_valid_name_hint(name_spelling)")?;
        Ok(name.map(|name| names::hint_in(name, Self::is_default_name_spelling)))
    }
}

/// Uses another value as an operand.
pub fn set_operand(py: Python<'_>, op: &Operation, index: usize, value: &SSAValue) -> PyResult<()> {
    join(py, &op.home.get(py)?.0, &value.home.get(py)?.0)?;
    let (_, value) = value.home.get(py)?;
    op.home.write(py, |body, id| body.set_operand(id, index, value))
}

#[pymethods]
impl OpResult {
    /// The operation that gives it.
    #[getter]
    fn op(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        slf.as_super().get().owner(slf.py())
    }
    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let name = Self::op(slf)?.bind(slf.py()).getattr("name")?;
        slf.as_super().get().show(slf.py(), "OpResult", &format!(" operation: {name},"))
    }
}

#[pymethods]
impl BlockArgument {
    /// The block that is given it.
    #[getter]
    fn block(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        slf.as_super().get().owner(slf.py())
    }
    /// Where it came from.
    #[getter]
    fn location(slf: &Bound<'_, Self>) -> PyResult<Py<PyAny>> {
        let loc = |body: &Body, id| match body.source(id) {
            Source::Block(block) => body.arg_loc(block, body.index(id)),
            Source::Op(op) => body.loc(op),
        };
        show_attr(slf.py(), slf.as_super().get().home.read(slf.py(), loc)?.to_attr(cx()))
    }
    #[setter]
    fn set_location(slf: &Bound<'_, Self>, new: &Bound<'_, PyAny>) -> PyResult<()> {
        let loc = Loc::attribute(read_attr(new)?);
        slf.as_super().get().home.write(slf.py(), |body, id| {
            if let Source::Block(block) = body.source(id) {
                body.set_arg_loc(block, body.index(id), loc);
            }
        })
    }
    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.as_super().get().show(slf.py(), "BlockArgument", "")
    }
}

/// One operand of one operation, or one block that it can jump to.
#[pyclass(frozen, module = "forklift.ir")]
pub struct Use {
    pub op: Py<Operation>,
    /// Its place among the operands or successors.
    #[pyo3(get)]
    pub index: usize,
    pub is_block: bool,
}

impl Use {
    fn operand(&self, py: Python<'_>) -> PyResult<Py<SSAValue>> {
        let at = |body: &Body, id: OpId| body.operands(id).nth(self.index);
        self.op.get().home.find(py, at)?.ok_or_else(|| erased("use"))
    }
}

#[pymethods]
impl Use {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.op)
    }
    #[classmethod]
    fn __class_getitem__(
        class: &Bound<'_, PyType>,
        item: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        crate::alias(class, item)
    }
    #[new]
    #[pyo3(signature = (operation, index, *, is_block = false))]
    fn new(operation: Py<Operation>, index: usize, is_block: bool) -> Self {
        Self { op: operation, index, is_block }
    }
    /// The operation that uses something.
    #[getter]
    fn operation(&self, py: Python<'_>) -> Py<Operation> {
        self.op.clone_ref(py)
    }
    /// What is used.
    #[getter]
    fn value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        if !self.is_block {
            return self.operand(py)?.into_py_any(py);
        }
        let at = |body: &Body, id: OpId| body.successors(id).get(self.index).copied();
        let block: Option<Py<Block>> = self.op.get().home.find(py, at)?;
        block.ok_or_else(|| erased("use"))?.into_py_any(py)
    }
    fn __eq__(&self, other: &Self) -> bool {
        (self.op.is(&other.op), self.index, self.is_block) == (true, other.index, other.is_block)
    }
    fn __hash__(&self) -> usize {
        self.op.as_ptr() as usize ^ self.index
    }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let name = self.op.bind(py).getattr("name")?;
        Ok(format!("<Use operation: {name}, index: {}>", self.index))
    }
}

/// The uses of a value or a block.
#[pyclass(frozen, module = "forklift.ir", name = "IRUses")]
pub struct Uses(pub Py<PyAny>);

impl Uses {
    fn all(&self, py: Python<'_>) -> PyResult<Vec<Use>> {
        match self.0.bind(py).cast::<SSAValue>() {
            Ok(value) => value.get().all_uses(py),
            Err(_) => self.0.bind(py).cast::<Block>()?.get().all_uses(py),
        }
    }
}

#[pymethods]
impl Uses {
    #[new]
    fn new(ir: Py<PyAny>) -> Self {
        Self(ir)
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.0)
    }
    /// The uses at this moment, so they can be changed in the loop.
    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        PyTuple::new(py, self.all(py)?)?.try_iter()?.into_bound_py_any(py)
    }
    fn __bool__(&self, py: Python<'_>) -> PyResult<bool> {
        match self.0.bind(py).cast::<SSAValue>() {
            Ok(value) => value.get().home.read(py, |body, id| !body.is_unused(id)),
            Err(_) => Ok(!self.all(py)?.is_empty()),
        }
    }
    /// How many there are.
    fn get_length(&self, py: Python<'_>) -> PyResult<usize> {
        match self.0.bind(py).cast::<SSAValue>() {
            Ok(value) => value.get().home.read(py, |body, id| body.uses(id).count()),
            Err(_) => Ok(self.all(py)?.len()),
        }
    }
}
