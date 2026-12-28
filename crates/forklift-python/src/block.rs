//! Blocks.

use std::sync::atomic::{AtomicBool, Ordering};

use forklift_ir::body::{BlockId, Body, OpId, OpRef, OpState, Place, Shift, ValueId};
use forklift_ir::location::{Diagnostic, Loc};
use pyo3::exceptions::{PyIndexError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};
use pyo3::{PyTraverseError, PyVisit};
use rustc_hash::FxHashSet;

use crate::arena::{Arena, Handles, Home, Row, Table, blank, erased, seen_from};
use crate::attribute::{read_attr, read_type};
use crate::copy::open_op;
use crate::names;
use crate::operation::{Operation, show_types};
use crate::region::Region;
use crate::state::{FromPython, cx};
use crate::text::Style;
use crate::value::{ERASED_KIND, SSAValue, Use, Uses};
use crate::writer::{write_block, write_part};

static CLASS: FromPython = FromPython::new("forklift.ir", "Block");

/// A block. `forklift.ir.Block` adds to it what can be written with the rest.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Block")]
pub struct Block {
    pub home: Home<BlockId>,
}

impl Row for BlockId {
    type Handle = Block;
    const WHAT: &'static str = "block";
    fn is_alive(self, body: &Body) -> bool {
        body.is_block_alive(self)
    }
    fn moved(self, by: Shift) -> Self {
        by.block(self)
    }
    fn table(handles: &Handles) -> &Table<Self> {
        &handles.blocks
    }
    fn home(handle: &Block) -> &Home<Self> {
        &handle.home
    }
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<Block>> {
        let new = blank::<Block>(CLASS.get(py)?)?;
        new.get().home.set(py, arena.clone_ref(py), self);
        Ok(new)
    }
}

/// The values made in a block that something outside of it uses.
fn used_outside(body: &Body, block: BlockId) -> Vec<ValueId> {
    let mut inside = FxHashSet::default();
    let mut made = body.args(block).to_vec();
    for op in body.block_ops(block) {
        inside.insert(op);
        made.extend(body.results(op));
        inside.extend(body.regions(op).iter().flat_map(|&region| body.ops_inside(region)));
    }
    made.retain(|&value| body.uses(value).any(|(user, _)| !inside.contains(&user)));
    made
}

/// Whether [`replace_with_erased`] ever did something. If not, checks needn't look for it.
static ANY_ERASED: AtomicBool = AtomicBool::new(false);

/// Whether an operation, or one inside it, uses a value that was erased.
pub fn uses_erased(op: OpRef<'_>) -> bool {
    if !ANY_ERASED.load(Ordering::Relaxed) {
        return false;
    }
    let (body, kind) = (op.body, cx().name(ERASED_KIND));
    let mut inside = op.regions().iter().flat_map(|&region| body.ops_inside(region));
    let is_erased = |value| body.maker(value).is_some_and(|maker| body.name(maker) == kind);
    let uses = |op| body.operands(op).any(is_erased);
    uses(op.id)
        || inside.any(|op| {
            uses(op) || body.child(op).is_some_and(|child| uses_erased(child.op(child.root())))
        })
}

/// What is wrong if an operation in no block uses something inside this one. The other checks don't
/// see it, because there is no such operation in MLIR.
pub fn used_from_outside(op: OpRef<'_>) -> Option<Box<Diagnostic>> {
    let body = op.body;
    let ops: Vec<_> = op.regions().iter().flat_map(|&region| body.ops_inside(region)).collect();
    let inside: FxHashSet<_> = ops.iter().copied().collect();
    let user = |value| body.uses(value).map(|(user, _)| user).find(|user| !inside.contains(user));
    let name = |op| cx().op_name(body.name(op));
    let wrong =
        |user, what: &str| Diagnostic::error(body.loc(user), format!("{} uses {what}", name(user)));
    for &maker in &ops {
        if let Some(user) = body.results(maker).find_map(user) {
            let what =
                format!("a result of {} but is not inside the region that defines it", name(maker));
            return Some(wrong(user, &what));
        }
    }
    let regions = ops.iter().chain([&op.id]).flat_map(|&op| body.regions(op));
    let blocks = regions.flat_map(|&region| body.region_blocks(region));
    if let Some(user) = blocks.flat_map(|block| body.args(block)).copied().find_map(user) {
        return Some(wrong(user, "a block argument but is not inside the region of its block"));
    }
    ops.iter()
        .find_map(|&op| body.child(op).and_then(|child| used_from_outside(child.op(child.root()))))
}

/// An error about a value that can't go because something uses it.
pub fn still_used(owner: &str) -> PyErr {
    PyValueError::new_err(format!(
        "Attempting to delete SSA value that still has uses of result of operation:\n{owner}"
    ))
}

/// Uses a value of an operation that stands for what was erased.
pub fn replace_with_erased(body: &mut Body, value: ValueId) {
    ANY_ERASED.store(true, Ordering::Relaxed);
    let kind = OpState::new(cx().name(ERASED_KIND), Loc::UNKNOWN);
    let op = body.create(kind.results(&[body.type_of(value)]));
    body.replace_uses(value, body.result(op, 0));
}

impl Block {
    /// The operations that can jump to it, with the index of the successor, the newest first.
    pub fn all_uses(&self, py: Python<'_>) -> PyResult<Vec<Use>> {
        let mut indices = Vec::new();
        let ops = self.home.find_all(py, |body, id| {
            let uses = body.block_uses(id);
            uses.map(|(op, index)| (indices.push(index), op).1).collect::<Vec<_>>()
        })?;
        let uses = ops.into_iter().zip(indices);
        Ok(uses.map(|(op, index)| Use { op, index, is_block: true }).collect())
    }
    /// Puts the functions in the block back among the operations around them. What was taken out of
    /// one lives on in its arena, so that can't be erased with it.
    fn open_ops(&self, py: Python<'_>) -> PyResult<()> {
        let holds_more =
            |body: &Body, op: &OpId| body.child(*op).is_some() || !body.regions(*op).is_empty();
        let ops = self.home.find_all(py, |body, id| {
            body.block_ops(id).filter(|op| holds_more(body, op)).collect::<Vec<_>>()
        })?;
        ops.iter().try_for_each(|op| open_op(py, op.get()))
    }
    /// Whether an operation is in the block or in something inside it.
    pub fn is_around(&self, py: Python<'_>, op: &Operation) -> PyResult<bool> {
        let (arena, block) = self.home.get(py)?;
        let Some(op) = seen_from(py, &arena, op.home.get(py)?)? else { return Ok(false) };
        arena.get().read(py, |body| {
            let mut outward = std::iter::successors(Some(op), |&op| body.parent(op));
            outward.any(|op| body.block_of(op) == Some(block))
        })
    }
}

#[pymethods]
impl Block {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        Self { home: Home::empty() }
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.home.traverse(&visit)
    }
    /// Makes the block, with arguments of these types.
    #[pyo3(name = "_make")]
    fn make(slf: &Bound<'_, Self>, arg_types: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = slf.py();
        let types =
            arg_types.try_iter()?.map(|ty| read_type(&ty?)).collect::<PyResult<Vec<_>>>()?;
        let arena = Arena::empty(py)?;
        let id = arena.get().write(py, |body| {
            let block = body.new_block();
            for ty in types {
                body.add_arg(block, ty, Loc::UNKNOWN);
            }
            block
        })?;
        slf.get().home.set(py, arena.clone_ref(py), id);
        Arena::keep(&arena, py, id, slf.as_unbound());
        Ok(())
    }

    // ---- Arguments ------------------------------------------------------------------------------

    /// The values that the block is given.
    #[getter]
    fn args<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.home.find_all(py, |body, id| body.args(id).to_vec())?)
    }
    /// The types of the values that the block is given.
    #[getter]
    fn arg_types<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let types = |body: &Body, id| body.args(id).iter().map(|&arg| body.type_of(arg)).collect();
        let types: Vec<_> = self.home.read(py, types)?;
        show_types(py, &types)
    }
    /// Adds an argument at an index.
    #[pyo3(signature = (arg_type, index, location = None))]
    fn insert_arg(
        &self,
        py: Python<'_>,
        arg_type: &Bound<'_, PyAny>,
        index: isize,
        location: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<SSAValue>> {
        let ty = read_type(arg_type)?;
        let loc = location.map_or(Ok(Loc::UNKNOWN), |loc| read_attr(loc).map(Loc::attribute))?;
        let count = self.home.read(py, |body, id| body.args(id).len())?;
        let Some(at) = usize::try_from(index).ok().filter(|&at| at <= count) else {
            return Err(PyValueError::new_err(format!(
                "Cannot insert block argument at index {index}, index must be in range [0, {count}]."
            )));
        };
        let new = self.home.write(py, |body, id| body.insert_arg(id, at, ty, loc))?;
        self.home.find(py, |_, _| Some(new))?.ok_or_else(|| erased("block argument"))
    }
    /// Takes away the argument at an index. Nothing may use it.
    #[pyo3(name = "_drop_arg")]
    fn drop_arg(&self, py: Python<'_>, index: usize) -> PyResult<()> {
        let fits =
            |body: &Body, id| body.args(id).get(index).is_some_and(|&value| body.is_unused(value));
        if !self.home.read(py, fits)? {
            return Err(PyIndexError::new_err(index));
        }
        self.home.write(py, |body, id| body.erase_arg(id, index))
    }

    // ---- Operations -----------------------------------------------------------------------------

    /// Whether there are no operations in it.
    #[getter]
    fn is_empty(&self, py: Python<'_>) -> PyResult<bool> {
        self.home.read(py, |body, id| body.first_op(id).is_none())
    }
    /// The first operation.
    #[getter]
    pub fn first_op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        self.home.find(py, Body::first_op)
    }
    /// The last operation.
    #[getter]
    pub fn last_op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        self.home.find(py, Body::last_op)
    }
    /// How many operations are directly in it.
    #[pyo3(name = "_op_count")]
    fn op_count(&self, py: Python<'_>) -> PyResult<usize> {
        self.home.read(py, |body, id| body.block_ops(id).count())
    }
    /// Puts an operation that is in no block before another one, or at the end.
    #[pyo3(name = "_put_op")]
    fn put_op(
        &self,
        py: Python<'_>,
        op: &Bound<'_, Operation>,
        before: Option<&Bound<'_, Operation>>,
    ) -> PyResult<()> {
        let new = op.get();
        if new.outside(py, Body::block_of)?.is_some() {
            let message = "Can't add to a block an operation already attached to a block.";
            return Err(PyValueError::new_err(message));
        }
        if new.is_around(py, &self.home)? {
            let message = "Can't add an operation to a block contained in the operation.";
            return Err(PyValueError::new_err(message));
        }
        let id = new.bring(py, &self.home.get(py)?.0)?;
        let (arena, block) = self.home.get(py)?;
        let place = match before {
            Some(next) => Place::Before(next.get().place(py)?.1),
            None => Place::End(block),
        };
        arena.get().write(py, |body| body.put(id, place))
    }
    /// Moves an operation of the block and all after it to a new block, which comes next.
    #[pyo3(name = "_split_at")]
    fn split_at(&self, py: Python<'_>, op: &Bound<'_, Operation>) -> PyResult<Py<Self>> {
        let (_, op) = op.get().place(py)?;
        let new = self.home.write(py, |body, _| body.split_block(op))?;
        self.home.find(py, |_, _| Some(new))?.ok_or_else(|| erased("block"))
    }
    /// Erases the block with all in it.
    #[pyo3(name = "_forget")]
    fn forget(&self, py: Python<'_>, safe_erase: bool) -> PyResult<()> {
        let used = self.home.read(py, used_outside)?;
        if safe_erase && let Some(&value) = used.first() {
            let value = self.home.find(py, |_, _| Some(value))?.ok_or_else(|| erased("value"))?;
            return Err(still_used(&value.get().owner(py)?.bind(py).str()?.to_string()));
        }
        self.open_ops(py)?;
        let used = self.home.read(py, used_outside)?;
        self.home.write(py, |body, id| {
            used.into_iter().for_each(|value| replace_with_erased(body, value));
            body.erase_block(id);
        })
    }

    // ---- Where it is ----------------------------------------------------------------------------

    /// The region that it is in.
    #[getter]
    fn parent(&self, py: Python<'_>) -> PyResult<Option<Py<Region>>> {
        self.home.find(py, Body::region_of)
    }
    /// The next block of the region.
    #[getter]
    pub fn next_block(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        self.home.find(py, Body::next_block)
    }
    /// The block before it in the region.
    #[getter]
    pub fn prev_block(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        self.home.find(py, Body::previous_block)
    }

    // ---- Uses and names -------------------------------------------------------------------------

    /// Its text on lines of its own, with names from a function. Its name with its arguments, and its
    /// last operation, can be left out.
    #[pyo3(name = "_text")]
    fn text(
        &self,
        py: Python<'_>,
        style: &Bound<'_, Style>,
        names: Py<PyAny>,
        head: bool,
        terminator: bool,
    ) -> PyResult<String> {
        write_part(py, &self.home, &style.get().0, &names, |out, block| {
            write_block(out, block, (head, terminator));
        })
    }

    /// The successors that it is, the newest first.
    #[getter]
    fn uses(slf: &Bound<'_, Self>) -> Uses {
        Uses(slf.clone().unbind().into_any())
    }
    /// The newest use.
    #[getter]
    fn first_use(&self, py: Python<'_>) -> PyResult<Option<Use>> {
        Ok(self.all_uses(py)?.into_iter().next())
    }
    /// The name that it should have in a text, or an empty one.
    #[getter]
    fn name_hint(&self, py: Python<'_>) -> PyResult<&'static str> {
        Ok(self.home.read(py, Body::block_name)?.map_or("", |name| cx().text(name)))
    }
    #[setter]
    fn set_name_hint(&self, py: Python<'_>, name: Option<&str>) -> PyResult<()> {
        let name = names::checked(py, name, "Block", names::is_default_block)?;
        self.home.write(py, |body, id| body.set_block_name(id, name))
    }
    /// Whether a block without a name could be written so.
    #[staticmethod]
    fn is_default_name_spelling(name_spelling: &str) -> bool {
        names::is_default_block(name_spelling)
    }
    /// Whether a text can have it as a name.
    #[staticmethod]
    fn is_valid_name_spelling(name_spelling: &str) -> bool {
        names::is_spelling(name_spelling)
    }
    /// Whether a block can have it as its name.
    #[staticmethod]
    fn is_valid_name_hint(name_hint: &str) -> bool {
        names::is_hint(name_hint, names::is_default_block)
    }
    /// Fails if a block can't have it as its name.
    #[staticmethod]
    fn validate_name_hint(py: Python<'_>, name_hint: &str) -> PyResult<()> {
        names::checked(py, Some(name_hint), "Block", names::is_default_block).map(drop)
    }
    /// The part of a name in a text that a block can have as its name.
    #[staticmethod]
    fn extract_valid_name_hint<'a>(
        py: Python<'_>,
        name_spelling: Option<&'a str>,
    ) -> PyResult<Option<&'a str>> {
        names::maybe_hint(py, name_spelling, names::is_default_block)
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
        Ok(name.map(|name| names::hint_in(name, names::is_default_block)))
    }
    /// An older name of `is_default_name_spelling`.
    #[staticmethod]
    fn is_default_block_name(py: Python<'_>, name: &str) -> PyResult<bool> {
        names::warn(py, c"Please use Block.is_default_name_spelling(name_spelling)")?;
        Ok(names::is_default_block(name))
    }
}
