//! Handles to values, blocks and regions.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use forklift_ir::body::{BlockId, Body, Mapping, OpId, Place, RegionId, Source, ValueId};
use forklift_ir::location::Loc;
use pyo3::IntoPyObjectExt as _;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use pyo3::{PyTraverseError, PyVisit};

use crate::data::Type;
use crate::module::{Spot, removed};
use crate::new;
use crate::operation::Operation;
use crate::wrong;

/// Handles are equal if they stand for the same thing.
macro_rules! same_by_id {
    ($($name:ident),*) => {$(
        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.spot.is(&other.spot) && self.id == other.id
            }
        }
        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                (self.spot.module.as_ptr() as usize, self.spot.number(), self.id).hash(state);
            }
        }
    )*};
}

same_by_id!(Value, Block, Region);

/// The ids of values that have to be in this body. An operation stands for its only result.
pub fn values_in(spot: &Spot, given: &[Bound<'_, PyAny>]) -> PyResult<Vec<ValueId>> {
    let one = |given: &Bound<'_, PyAny>| {
        let value = match given.cast::<Operation>() {
            Ok(op) => op.get().result(given.py())?,
            Err(_) => given.cast::<Value>()?.get().same(given.py())?,
        };
        if !value.spot.is(spot) {
            return Err(wrong("the value is in another function or module"));
        }
        Ok(value.id)
    };
    given.iter().map(one).collect()
}

/// A result of an operation, or an argument of a block.
#[pyclass(frozen, eq, hash, module = "forklift")]
pub struct Value {
    pub spot: Spot,
    pub id: ValueId,
}

impl Value {
    fn read<T>(&self, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        let alive = |body: &Body| match body.source(self.id) {
            Source::Op(op) => body.is_alive(op),
            Source::Block(block) => {
                body.is_block_alive(block)
                    && body.args(block).get(body.index(self.id)) == Some(&self.id)
            }
        };
        self.spot.read(|_, body| alive(body).then(|| read(body)))?.ok_or_else(|| removed("value"))
    }
    /// The same value again, if it is still there.
    fn same(&self, py: Python<'_>) -> PyResult<Self> {
        self.read(|_| ())?;
        Ok(self.spot.value(py, self.id))
    }
}

#[pymethods]
impl Value {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.spot.module)
    }
    #[getter]
    pub fn r#type(&self) -> PyResult<Type> {
        Ok(self.spot.cx().ty(self.read(|body| body.type_of(self.id))?))
    }
    #[setter]
    fn set_type(&self, given: &Bound<'_, PyAny>) -> PyResult<()> {
        let ty = self.spot.cx().read_type(given)?;
        self.read(|_| ())?;
        self.spot.write(|body| body.set_type(self.id, ty))
    }
    /// The operation or the block that gives the value.
    #[getter]
    fn owner(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self.read(|body| body.source(self.id))? {
            Source::Op(op) => self.spot.op(py, op)?.into_py_any(py),
            Source::Block(block) => self.spot.block(py, block).into_py_any(py),
        }
    }
    /// The operation that gives the value, or `None` for an argument.
    #[getter]
    fn op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        let op = self.read(|body| body.maker(self.id))?;
        self.spot.optional_op(py, op)
    }
    /// Its place among the results or the arguments.
    #[getter]
    fn index(&self) -> PyResult<usize> {
        self.read(|body| body.index(self.id))
    }
    /// Where it is used, the newest use first.
    #[getter]
    fn uses(&self, py: Python<'_>) -> PyResult<Vec<Use>> {
        let uses = self.read(|body| body.uses(self.id).collect::<Vec<_>>())?;
        let handle = |(op, index)| Ok(Use { operation: self.spot.op(py, op)?, index });
        uses.into_iter().map(handle).collect()
    }
    /// Uses another value wherever this one is used.
    fn replace_all_uses_with(&self, other: Bound<'_, PyAny>) -> PyResult<()> {
        self.read(|_| ())?;
        let other = values_in(&self.spot, &[other])?[0];
        self.spot.write(|body| body.replace_uses(self.id, other))
    }
}

/// One operand of an operation.
#[pyclass(frozen, get_all, module = "forklift")]
pub struct Use {
    /// The operation.
    operation: Py<Operation>,
    /// The number of the operand.
    index: usize,
}

/// A list of operations that run one after the other.
#[pyclass(frozen, eq, hash, module = "forklift")]
pub struct Block {
    pub spot: Spot,
    pub id: BlockId,
}

impl Block {
    /// The block's id, if it is in this body.
    pub fn in_body(&self, spot: &Spot) -> PyResult<BlockId> {
        self.read(|_| ())?;
        if !self.spot.is(spot) {
            return Err(wrong("the block is in another function or module"));
        }
        Ok(self.id)
    }
    fn read<T>(&self, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        let alive = |body: &Body| body.is_block_alive(self.id);
        self.spot.read(|_, body| alive(body).then(|| read(body)))?.ok_or_else(|| removed("block"))
    }
    /// Puts an operation or a description of one at a place in this block.
    fn put(&self, given: &Bound<'_, PyAny>, place: Place) -> PyResult<Py<Operation>> {
        self.read(|_| ())?;
        let py = given.py();
        let id = match given.cast::<Operation>() {
            Ok(op) => self.detached(op.get())?,
            Err(_) => new::create(&self.spot, given)?,
        };
        self.spot.write(|body| body.put(id, place))?;
        self.spot.op(py, id)
    }
    fn detached(&self, op: &Operation) -> PyResult<OpId> {
        let free = op.around(|body| {
            // The block must not be inside the operation.
            let outer = body.region_of(self.id).and_then(|region| body.owner(region));
            let around = outer.is_some_and(|outer| outer == op.id || body.encloses(op.id, outer));
            body.block_of(op.id).is_none() && !around
        })?;
        if !op.spot.is(&self.spot) {
            return Err(wrong("the operation is in another function or module; use insert_copy"));
        }
        if !free {
            return Err(wrong("the operation is still in a block; detach it first"));
        }
        Ok(op.id)
    }
    fn beside(&self, other: &Operation) -> PyResult<()> {
        let block = other.around(|body| body.block_of(other.id))?;
        if other.spot.is(&self.spot) && block == Some(self.id) {
            return Ok(());
        }
        Err(wrong("the other operation isn't in this block"))
    }
}

/// An operation in a body of its own, with arguments in place of the values that it uses from
/// outside. Each such argument comes with the value that it stands for.
type CopiedOut = (Body, OpId, Vec<(ValueId, ValueId)>);

fn copy_out(
    body: &Body,
    op: OpId,
    given: &[(ValueId, ValueId)],
    same: bool,
) -> Result<CopiedOut, &'static str> {
    if !body.successors(op).is_empty() {
        return Err("an operation that jumps to other blocks can't be copied");
    }
    let mut copy = Body::new(body.name(op), Loc::UNKNOWN, 0);
    if op == body.root() {
        let stub = copy.create_stub(std::sync::Arc::new(body.clone()));
        return Ok((copy, stub, Vec::new()));
    }
    let arguments = copy.new_block();
    let mut map = Mapping::default();
    let mut outside = Vec::new();
    for value in uses_from_outside(body, op) {
        let new = given.iter().find(|pair| pair.0 == value).map(|pair| pair.1);
        let new = new.or(same.then_some(value));
        let new = new.ok_or("the operation uses a value that isn't in `values`")?;
        let argument = copy.add_arg(arguments, body.type_of(value), Loc::UNKNOWN);
        map.values.insert(value, argument);
        outside.push((argument, new));
    }
    let id = copy.copy_op(Some(body), op, &mut map);
    Ok((copy, id, outside))
}

/// The values that an operation and those inside it use, and that aren't made inside.
fn uses_from_outside(body: &Body, op: OpId) -> BTreeSet<ValueId> {
    let regions = body.regions(op).iter().flat_map(|&region| body.ops_inside(region));
    let users = std::iter::once(op).chain(regions);
    let is_outside = |&value: &ValueId| {
        let maker = match body.source(value) {
            Source::Op(maker) => Some(maker),
            Source::Block(block) => body.region_of(block).and_then(|region| body.owner(region)),
        };
        !maker.is_some_and(|maker| maker == op || body.encloses(op, maker))
    };
    users.flat_map(|user| body.operands(user)).filter(is_outside).collect()
}

#[pymethods]
impl Block {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.spot.module)
    }
    /// Its arguments.
    #[getter]
    fn args(&self, py: Python<'_>) -> PyResult<Vec<Value>> {
        let ids = self.read(|body| body.args(self.id).to_vec())?;
        Ok(ids.into_iter().map(|id| self.spot.value(py, id)).collect())
    }
    /// Adds an argument at the end, or at an index.
    #[pyo3(signature = (r#type, index = None))]
    fn add_arg(
        &self,
        py: Python<'_>,
        r#type: &Bound<'_, PyAny>,
        index: Option<usize>,
    ) -> PyResult<Value> {
        let ty = self.spot.cx().read_type(r#type)?;
        let count = self.read(|body| body.args(self.id).len())?;
        let index = index.unwrap_or(count);
        if index > count {
            return Err(wrong(format!("there are only {count} arguments")));
        }
        let id = self.spot.write(|body| body.insert_arg(self.id, index, ty, Loc::UNKNOWN))?;
        Ok(self.spot.value(py, id))
    }
    /// Takes an argument away. Nothing may use it.
    fn erase_arg(&self, index: usize) -> PyResult<()> {
        let unused =
            self.read(|body| body.args(self.id).get(index).map(|&arg| body.is_unused(arg)))?;
        match unused {
            Some(true) => self.spot.write(|body| body.erase_arg(self.id, index)),
            Some(false) => Err(wrong("the argument is still used")),
            None => Err(wrong(format!("there is no argument {index}"))),
        }
    }
    /// Its operations.
    #[getter]
    fn ops(&self, py: Python<'_>) -> PyResult<Vec<Py<Operation>>> {
        let ids = self.read(|body| body.block_ops(self.id).collect::<Vec<_>>())?;
        ids.into_iter().map(|id| self.spot.op(py, id)).collect()
    }
    #[getter]
    fn first_op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        let op = self.read(|body| body.first_op(self.id))?;
        self.spot.optional_op(py, op)
    }
    #[getter]
    fn last_op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        let op = self.read(|body| body.last_op(self.id))?;
        self.spot.optional_op(py, op)
    }
    /// The region that it is in.
    #[getter]
    fn parent(&self, py: Python<'_>) -> PyResult<Option<Region>> {
        let region = self.read(|body| body.region_of(self.id))?;
        Ok(region.map(|id| self.spot.region(py, id)))
    }
    /// The operation around it.
    #[getter]
    fn parent_op(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        let op = self.read(|body| body.region_of(self.id).and_then(|region| body.owner(region)))?;
        self.spot.optional_op(py, op)
    }
    /// The next block of the region.
    #[getter]
    fn next_block(&self, py: Python<'_>) -> PyResult<Option<Self>> {
        let next = self.read(|body| body.next_block(self.id))?;
        Ok(next.map(|id| self.spot.block(py, id)))
    }
    /// Puts an operation at the end. That is a description, or an operation that was detached.
    fn add_op(&self, op: &Bound<'_, PyAny>) -> PyResult<Py<Operation>> {
        self.put(op, Place::End(self.id))
    }
    /// Puts an operation before another one.
    fn insert_op_before(
        &self,
        op: &Bound<'_, PyAny>,
        other: &Operation,
    ) -> PyResult<Py<Operation>> {
        self.beside(other)?;
        self.put(op, Place::Before(other.id))
    }
    /// Puts an operation after another one.
    fn insert_op_after(&self, op: &Bound<'_, PyAny>, other: &Operation) -> PyResult<Py<Operation>> {
        self.beside(other)?;
        self.put(op, Place::After(other.id))
    }
    /// Puts a copy of an operation, from any function of any module with the same context, at the
    /// end. The values that it uses from outside are looked up in `values`.
    #[pyo3(signature = (op, values = None))]
    fn insert_copy(
        &self,
        py: Python<'_>,
        op: &Operation,
        values: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Py<Operation>> {
        if !op.spot.cx().is(self.spot.cx()) {
            return Err(wrong("the modules have different contexts"));
        }
        self.read(|_| ())?;
        let mut given = Vec::new();
        for (old, new) in values.into_iter().flat_map(|values| values.iter()) {
            given.push((values_in(&op.spot, &[old])?[0], values_in(&self.spot, &[new])?[0]));
        }
        let same = op.spot.is(&self.spot);
        // Both may be in one module, which can't be read and changed at once.
        let (copy, copied, outside) =
            op.around(|body| copy_out(body, op.id, &given, same))?.map_err(wrong)?;
        let mut map = Mapping::default();
        map.values.extend(outside);
        let id = self.spot.write(|body| {
            let id = body.copy_op(Some(&copy), copied, &mut map);
            body.put(id, Place::End(self.id));
            id
        })?;
        self.spot.op(py, id)
    }
    /// Takes the operations from this one on to a new block, which comes after this one.
    fn split_before(&self, py: Python<'_>, op: &Operation) -> PyResult<Self> {
        self.beside(op)?;
        let id = self.spot.write(|body| body.split_block(op.id))?;
        Ok(self.spot.block(py, id))
    }
    /// Erases it and all inside it. Nothing may use its values or jump to it.
    fn erase(&self) -> PyResult<()> {
        if self.read(|body| is_needed(body, self.id))? {
            return Err(wrong("the block or a value in it is still used outside it"));
        }
        self.spot.write(|body| body.erase_block(self.id))
    }
}

/// Whether something outside a block uses a value of it or jumps to it.
fn is_needed(body: &Body, block: BlockId) -> bool {
    let is_inside = |user: OpId| {
        let mut around = std::iter::successors(Some(user), |&op| body.parent(op));
        around.any(|op| body.block_of(op) == Some(block))
    };
    let results = body.block_ops(block).flat_map(|op| body.results(op));
    let mut values = body.args(block).iter().copied().chain(results);
    let mut others =
        body.region_of(block).into_iter().flat_map(|region| body.region_blocks(region));
    values.any(|value| body.uses(value).any(|(user, _)| !is_inside(user)))
        || others.any(|other| other != block && body.block_successors(other).contains(&block))
}

/// The blocks that an operation holds.
#[pyclass(frozen, eq, hash, module = "forklift")]
pub struct Region {
    pub spot: Spot,
    pub id: RegionId,
}

impl Region {
    fn read<T>(&self, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        let alive = |body: &Body| {
            let holds = |owner| body.is_alive(owner) && body.regions(owner).contains(&self.id);
            body.owner(self.id).is_some_and(holds)
        };
        self.spot.read(|_, body| alive(body).then(|| read(body)))?.ok_or_else(|| removed("region"))
    }
    /// The operations of all blocks.
    pub fn ops(&self, py: Python<'_>) -> PyResult<Vec<Py<Operation>>> {
        let ids = self.read(|body| {
            body.region_blocks(self.id).flat_map(|id| body.block_ops(id)).collect::<Vec<_>>()
        })?;
        ids.into_iter().map(|id| self.spot.op(py, id)).collect()
    }
}

#[pymethods]
impl Region {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.spot.module)
    }
    /// Its blocks.
    #[getter]
    fn blocks(&self, py: Python<'_>) -> PyResult<Vec<Block>> {
        let ids = self.read(|body| body.region_blocks(self.id).collect::<Vec<_>>())?;
        Ok(ids.into_iter().map(|id| self.spot.block(py, id)).collect())
    }
    /// Its only block.
    #[getter]
    fn block(&self, py: Python<'_>) -> PyResult<Block> {
        match self.read(|body| body.single_block(self.id))? {
            Some(id) => Ok(self.spot.block(py, id)),
            None => Err(wrong("the region doesn't have exactly one block")),
        }
    }
    /// The operations of all its blocks.
    #[getter(ops)]
    fn all_ops(&self, py: Python<'_>) -> PyResult<Vec<Py<Operation>>> {
        self.ops(py)
    }
    /// The operation that holds it.
    #[getter]
    fn parent_op(&self, py: Python<'_>) -> PyResult<Py<Operation>> {
        let owner = self.read(|body| body.owner(self.id))?;
        self.spot.op(py, owner.ok_or_else(|| removed("region"))?)
    }
    /// Adds a block with arguments of these types at the end.
    #[pyo3(signature = (arg_types = Vec::new()))]
    fn add_block(&self, py: Python<'_>, arg_types: Vec<Bound<'_, PyAny>>) -> PyResult<Block> {
        self.read(|_| ())?;
        let types = arg_types.iter().map(|ty| self.spot.cx().read_type(ty));
        let types = types.collect::<PyResult<Vec<_>>>()?;
        let id = self.spot.write(|body| {
            let block = body.append_block(self.id);
            types.into_iter().for_each(|ty| {
                body.add_arg(block, ty, Loc::UNKNOWN);
            });
            block
        })?;
        Ok(self.spot.block(py, id))
    }
}
