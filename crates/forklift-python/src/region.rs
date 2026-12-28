//! Regions.

use forklift_ir::body::{BlockId, Body, RegionId, Shift};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};
use pyo3::{PyTraverseError, PyVisit};

use crate::arena::{Arena, Handles, Home, Row, Table, blank, join};
use crate::block::Block;
use crate::copy::{Copying, open};
use crate::operation::Operation;
use crate::state::FromPython;
use crate::text::Style;
use crate::writer::write_part;

static CLASS: FromPython = FromPython::new("forklift.ir", "Region");

/// A region. `forklift.ir.Region` adds to it what can be written with the rest.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Region")]
pub struct Region {
    pub home: Home<RegionId>,
}

impl Row for RegionId {
    type Handle = Region;
    const WHAT: &'static str = "region";
    fn is_alive(self, body: &Body) -> bool {
        body.owner(self).is_none_or(|op| body.is_alive(op))
    }
    fn moved(self, by: Shift) -> Self {
        by.region(self)
    }
    fn table(handles: &Handles) -> &Table<Self> {
        &handles.regions
    }
    fn home(handle: &Region) -> &Home<Self> {
        &handle.home
    }
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<Region>> {
        let new = blank::<Region>(CLASS.get(py)?)?;
        new.get().home.set(py, arena.clone_ref(py), self);
        Ok(new)
    }
}

impl Region {
    /// Fails if an operation holds the region.
    pub fn ensure_detached(&self, py: Python<'_>) -> PyResult<()> {
        if self.home.read(py, Body::owner)?.is_none() {
            return Ok(());
        }
        let message = "Cannot add region that is already attached on an operation.";
        Err(PyValueError::new_err(message))
    }
}

#[pymethods]
impl Region {
    /// Its text, with names from a function. The arguments of the first block, the name of an empty
    /// one, and the last operation of the first block can be left out.
    #[pyo3(name = "_text")]
    fn text(
        &self,
        py: Python<'_>,
        style: &Bound<'_, Style>,
        names: Py<PyAny>,
        entry_args: bool,
        empty_block: bool,
        terminators: bool,
    ) -> PyResult<String> {
        write_part(py, &self.home, &style.get().0, &names, |out, region| {
            out.region(region, entry_args, terminators, empty_block);
        })
    }
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        Self { home: Home::empty() }
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.home.traverse(&visit)
    }
    /// Makes the region, without blocks.
    #[pyo3(name = "_make")]
    fn make(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let arena = Arena::empty(py)?;
        let id = arena.get().write(py, Body::new_region)?;
        slf.get().home.set(py, arena.clone_ref(py), id);
        Arena::keep(&arena, py, id, slf.as_unbound());
        Ok(())
    }
    /// The operation that holds it.
    #[getter]
    fn parent(&self, py: Python<'_>) -> PyResult<Option<Py<Operation>>> {
        self.home.find(py, Body::owner)
    }
    /// The first block, where control enters.
    #[getter]
    pub fn first_block(&self, py: Python<'_>) -> PyResult<Option<Py<Block>>> {
        self.home.find(py, Body::entry)
    }
    /// The last block.
    #[getter]
    pub fn last_block(&self, py: Python<'_>) -> PyResult<Option<Py<Block>>> {
        self.home.find(py, Body::last_block)
    }
    /// Puts a block that is in no region before another one, or at the end.
    #[pyo3(name = "_put_block")]
    fn put_block(
        &self,
        py: Python<'_>,
        block: &Bound<'_, Block>,
        before: Option<&Bound<'_, Block>>,
    ) -> PyResult<()> {
        let new = &block.get().home;
        if new.read(py, Body::region_of)?.is_some() {
            let message = "Can't add to a region a block already attached to a region.";
            return Err(PyValueError::new_err(message));
        }
        if let Some(op) = self.parent(py)?
            && block.get().is_around(py, op.get())?
        {
            let message = "Can't add a block to a region contained in the block.";
            return Err(PyValueError::new_err(message));
        }
        join(py, &self.home.get(py)?.0, &new.get(py)?.0)?;
        let (_, new) = new.get(py)?;
        let before = place(py, before)?;
        self.home.write(py, |body, id| body.put_block(new, id, before))
    }
    /// Takes a block out of the region, and keeps it.
    #[pyo3(name = "_take_block")]
    fn take_block(&self, py: Python<'_>, block: &Bound<'_, Block>) -> PyResult<()> {
        self.home.read(py, |_, _| ())?;
        block.get().home.write(py, Body::detach_block)
    }
    /// Moves all blocks to another region, before a block of it or at the end.
    #[pyo3(name = "_move_to")]
    fn move_to(
        &self,
        py: Python<'_>,
        region: &Bound<'_, Self>,
        before: Option<&Bound<'_, Block>>,
    ) -> PyResult<()> {
        join(py, &self.home.get(py)?.0, &region.get().home.get(py)?.0)?;
        let (_, to) = region.get().home.get(py)?;
        let before = place(py, before)?;
        self.home.write(py, |body, from| body.move_blocks(from, to, before))
    }
    /// Copies all blocks to another region, before a block of it or at the end. The dictionaries say
    /// what stands for what, and learn what was copied.
    #[pyo3(name = "_copy_to", signature = (region, before, value_mapper, block_mapper, names))]

    fn copy_to(
        &self,
        py: Python<'_>,
        region: &Bound<'_, Self>,
        before: Option<&Bound<'_, Block>>,
        value_mapper: Option<Py<PyDict>>,
        block_mapper: Option<Py<PyDict>>,
        names: bool,
    ) -> PyResult<()> {
        let copying = Copying { values: value_mapper, blocks: block_mapper, names };
        if !copying.can_share() {
            let (arena, id) = self.home.get(py)?;
            open(py, &arena, vec![id])?;
        }
        join(py, &self.home.get(py)?.0, &region.get().home.get(py)?.0)?;
        let mut map = copying.start(py, &self.home.get(py)?.0)?;
        let (_, to) = region.get().home.get(py)?;
        let before = place(py, before)?;
        self.home.write(py, |body, from| body.copy_blocks(None, from, to, before, &mut map))?;
        copying.finish(py, &self.home.get(py)?.0, &map)
    }
}

fn place(py: Python<'_>, before: Option<&Bound<'_, Block>>) -> PyResult<Option<BlockId>> {
    before.map(|next| Ok(next.get().home.get(py)?.1)).transpose()
}
