//! Descriptions of operations that don't exist yet.

use forklift_ir::body::{Body, OpId, OpState};
use forklift_ir::data::{Attr, Str};
use forklift_ir::dialect::OpDef;
use forklift_ir::location::Loc;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::block::{Block, values_in};
use crate::data::Context;
use crate::module::Spot;

/// What a new operation is to be made from. It becomes one when it is put into a block.
#[pyclass(frozen, get_all, subclass, module = "forklift")]
pub struct Op {
    /// The name of its kind.
    name: String,
    /// Values, or operations with one result.
    operands: Vec<Py<PyAny>>,
    /// Types, or their texts.
    result_types: Vec<Py<PyAny>>,
    /// The attributes, whether its declaration names them or not.
    attributes: Py<PyDict>,
    /// The blocks that it can jump to.
    successors: Vec<Py<Block>>,
    /// How many regions it has. They have no blocks at first.
    regions: usize,
}

#[pymethods]
impl Op {
    #[new]
    #[pyo3(signature = (
        name, operands = Vec::new(), result_types = Vec::new(), attributes = None, *,
        successors = Vec::new(), regions = 0
    ))]
    fn new(
        py: Python<'_>,
        name: String,
        operands: Vec<Py<PyAny>>,
        result_types: Vec<Py<PyAny>>,
        attributes: Option<Py<PyDict>>,
        successors: Vec<Py<Block>>,
        regions: usize,
    ) -> Self {
        let attributes = attributes.unwrap_or_else(|| PyDict::new(py).unbind());
        Self { name, operands, result_types, attributes, successors, regions }
    }
    fn __repr__(&self) -> String {
        format!("<Op {}>", self.name)
    }
}

/// Makes the operation that a description tells of, in no block yet.
pub fn create(spot: &Spot, given: &Bound<'_, PyAny>) -> PyResult<OpId> {
    let state = given.cast::<Op>()?.get().state(given.py(), spot)?;
    let regions = given.cast::<Op>()?.get().regions;
    let owns_body = spot.cx().0.op_def(state.name).is_some_and(OpDef::owns_body);
    spot.write(
        |body| if owns_body { stub(body, &state, regions) } else { op(body, state, regions) },
    )
}

fn op(body: &mut Body, mut state: OpState, regions: usize) -> OpId {
    state.regions = (0..regions).map(|_| body.new_region()).collect();
    body.create(state)
}

fn stub(body: &mut Body, state: &OpState, regions: usize) -> OpId {
    let mut child = Body::new(state.name, state.loc, regions);
    child.set_properties(child.root(), state.properties);
    child.set_attrs(child.root(), state.attrs.unwrap_or(Attr::EMPTY));
    body.create_stub(Box::new(child))
}

impl Op {
    /// All but the regions.
    fn state(&self, py: Python<'_>, spot: &Spot) -> PyResult<OpState> {
        let cx = spot.cx();
        let mut state = OpState::new(cx.0.name(&self.name), Loc::UNKNOWN);
        let operands: Vec<_> = self.operands.iter().map(|value| value.bind(py).clone()).collect();
        state.operands = values_in(spot, &operands)?.into();
        for ty in &self.result_types {
            state.results.push(cx.read_type(ty.bind(py))?);
        }
        for block in &self.successors {
            state.successors.push(block.get().in_body(spot)?);
        }
        self.sort_attributes(cx.read_dict(self.attributes.bind(py))?, cx, &mut state);
        Ok(state)
    }
    /// Attributes that the declaration names are properties.
    fn sort_attributes(&self, given: Attr, cx: &Context, state: &mut OpState) {
        let definition = cx.0.op_def(state.name);
        let is_named = |entry: &(Str, Attr)| {
            let name = cx.0.text(entry.0);
            definition.is_some_and(|definition| definition.properties.iter().any(|one| one == name))
        };
        let (named, others) = cx.0.entries(given).iter().partition(|entry| is_named(entry));
        state.properties = definition.map(|_| cx.0.dict(named));
        state.attrs = Some(cx.0.dict(others));
    }
}
