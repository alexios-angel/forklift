//! Copies of operations and regions.

use std::hash::Hash;

use forklift_ir::body::{Body, Mapping, OpId, RegionId};
use forklift_ir::ids::Id as _;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustc_hash::FxHashMap;

use crate::arena::{Arena, Row, dissolve, gather, join};
use crate::operation::Operation;

/// How to copy: which values and blocks stand for others, and whether names go along.
pub struct Copying {
    pub values: Option<Py<PyDict>>,
    pub blocks: Option<Py<PyDict>>,
    pub names: bool,
}

/// Copies an operation with all in it.
pub fn copy_op(py: Python<'_>, op: &Operation, how: &Copying) -> PyResult<Py<Operation>> {
    if !how.can_share() {
        open_op(py, op)?;
        return copy_in(py, op, how);
    }
    let (arena, id) = op.place(py)?;
    gather(py, &arena)?;
    if arena.get().is_body_of(py, id) {
        // The copy shares the body until one of them changes.
        let copy = Arena::of_body(py, arena.get().share(py)?)?;
        return Arena::handle(&copy, py, OpId::new(0));
    }
    copy_in(py, op, how)
}

/// Copies an operation in the arena where it is.
fn copy_in(py: Python<'_>, op: &Operation, how: &Copying) -> PyResult<Py<Operation>> {
    let mut map = how.start(py, &op.place(py)?.0)?;
    let (arena, id) = op.place(py)?;
    let copy = arena.get().write(py, |body| body.copy_op(None, id, &mut map))?;
    how.finish(py, &arena, &map)?;
    Arena::handle(&arena, py, copy)
}

/// Puts an operation, if it has a body of its own, and the functions inside it back among the
/// operations around them.
pub fn open_op(py: Python<'_>, op: &Operation) -> PyResult<()> {
    dissolve(py, &op.home.get(py)?.0)?;
    let regions = op.home.read(py, |body, id| body.regions(id).to_vec())?;
    open(py, &op.home.get(py)?.0, regions)
}

/// Puts the functions inside some regions back among the operations around them, so that each value in
/// them can be told apart from its copy.
pub fn open(py: Python<'_>, arena: &Py<Arena>, mut waiting: Vec<RegionId>) -> PyResult<()> {
    while let Some(region) = waiting.pop() {
        let stubs = arena.get().read(py, |body| {
            let mut stubs = body.ops_inside(region);
            stubs.retain(|&op| body.child(op).is_some());
            stubs
        })?;
        for stub in stubs {
            let function = Arena::handle(arena, py, stub)?;
            let home = &function.get().home;
            dissolve(py, &home.get(py)?.0)?;
            waiting.extend(home.read(py, |body, id| body.regions(id).to_vec())?);
        }
    }
    Ok(())
}

impl Copying {
    /// Whether a copy of a function can be the same body until one of them changes. It can't if the
    /// caller wants to know each value inside, or no names.
    pub fn can_share(&self) -> bool {
        self.names && self.values.is_none() && self.blocks.is_none()
    }
    /// What stands for what before anything is copied. All of it ends up in one arena.
    pub fn start(&self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Mapping> {
        let blocks = numbers(py, self.blocks.as_ref(), arena)?;
        let values = numbers(py, self.values.as_ref(), arena)?;
        // Another arena may have come in with the values.
        let blocks =
            if values.is_empty() { blocks } else { numbers(py, self.blocks.as_ref(), arena)? };
        Ok(Mapping { values, blocks })
    }
    /// Tells the dictionaries what was copied.
    pub fn finish(&self, py: Python<'_>, arena: &Py<Arena>, map: &Mapping) -> PyResult<()> {
        if self.names {
            arena.get().write(py, |body| copy_names(body, map))?;
        }
        learn(py, self.values.as_ref(), arena, &map.values)?;
        learn(py, self.blocks.as_ref(), arena, &map.blocks)
    }
}

fn copy_names(body: &mut Body, map: &Mapping) {
    for (&old, &new) in &map.values {
        if let Some(name) = body.value_name(old) {
            body.set_value_name(new, Some(name));
        }
    }
}

fn numbers<I: Row + Hash>(
    py: Python<'_>,
    dict: Option<&Py<PyDict>>,
    arena: &Py<Arena>,
) -> PyResult<FxHashMap<I, I>> {
    let Some(dict) = dict else { return Ok(FxHashMap::default()) };
    let mut pairs = Vec::new();
    for (old, new) in dict.bind(py) {
        let (old, new) = (old.cast_into::<I::Handle>()?, new.cast_into::<I::Handle>()?);
        if I::home(old.get()).get(py).is_err() {
            continue; // Nothing can use what was erased.
        }
        join(py, arena, &I::home(old.get()).get(py)?.0)?;
        join(py, arena, &I::home(new.get()).get(py)?.0)?;
        pairs.push((old, new));
    }
    let number =
        |handle: &Bound<'_, I::Handle>| -> PyResult<I> { Ok(I::home(handle.get()).get(py)?.1) };
    pairs.iter().map(|(old, new)| Ok((number(old)?, number(new)?))).collect()
}

fn learn<I: Row + Hash>(
    py: Python<'_>,
    dict: Option<&Py<PyDict>>,
    arena: &Py<Arena>,
    map: &FxHashMap<I, I>,
) -> PyResult<()> {
    let Some(dict) = dict else { return Ok(()) };
    for (&old, &new) in map {
        dict.bind(py).set_item(Arena::handle(arena, py, old)?, Arena::handle(arena, py, new)?)?;
    }
    Ok(())
}
