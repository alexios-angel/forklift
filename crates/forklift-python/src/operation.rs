//! Operations.

use forklift_ir::body::{BlockId, Body, OpId, OpState, Shift, ValueId};
use forklift_ir::data::{Attr, OpName, Str, Type};
use forklift_ir::dialect::{Make, OpDef, Print, Trait};
use forklift_ir::ids::Id as _;
use forklift_ir::location::Loc;
use forklift_ir::text::{MAX_DEPTH, print_op};
use forklift_ir::verify::{verify_alone, verify_in};
use pyo3::exceptions::{PyRecursionError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyMapping, PyTuple, PyType};
use pyo3::{PyClass, PyTraverseError, PyVisit, intern};
use rustc_hash::FxHashSet;
use smallvec::SmallVec;
use std::iter;
use std::sync::{Arc, OnceLock};

use crate::arena::{
    Arena, Handles, Home, Row, Table, Wanted, blank, current, join, lend, read_alive, seen_from,
};
use crate::attribute::{read_attr, read_type, show_attr, show_type};
use crate::block::{Block, used_from_outside, uses_erased};
use crate::copy::{Copying, copy_op, open_op};
use crate::parser::read_with;
use crate::places::Plan;
use crate::region::Region;
use crate::state::{self, FromPython, cx, verify_error};
use crate::text::Style;
use crate::value::{SSAValue, read_value};
use crate::views::{AttributeMap, OpOperands};
use crate::writer::{write_all, write_part, write_with};

static UNREGISTERED: FromPython = FromPython::new("forklift.dialects.builtin", "UnregisteredOp");
pub static SSA_VALUES: FromPython = FromPython::new("forklift.ir", "SSAValues");
static LOAD: FromPython = FromPython::new("forklift.dialects", "class_of_operation");

/// An operation. `forklift.ir.Operation` adds to it what can be written with the rest.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Operation")]
pub struct Operation {
    pub home: Home<OpId>,
    /// The results never change, so their tuple is kept.
    results: OnceLock<Py<PyAny>>,
}

impl Row for OpId {
    type Handle = Operation;
    const WHAT: &'static str = "operation";
    fn is_alive(self, body: &Body) -> bool {
        body.is_alive(self)
    }
    fn moved(self, by: Shift) -> Self {
        by.op(self)
    }
    fn table(handles: &Handles) -> &Table<Self> {
        &handles.ops
    }
    fn home(handle: &Operation) -> &Home<Self> {
        &handle.home
    }
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<Operation>> {
        let about = |body: &Body, id| (body.name(id), body.child(id).is_some());
        let (name, is_stub) = read_alive(py, arena, self, about)?;
        let new = blank::<Operation>(&class_of(py, name)?)?;
        if is_stub {
            let child = Arena::child(arena, py, self)?;
            let root = Self::new(0);
            new.get().home.set(py, child.clone_ref(py), root);
            Arena::keep(&child, py, root, &new);
        } else {
            new.get().home.set(py, arena.clone_ref(py), self);
        }
        Ok(new)
    }
}

/// The class for operations of a kind.
fn class_of(py: Python<'_>, name: OpName) -> PyResult<Bound<'_, PyAny>> {
    if let Some(class) = state::op_class(py, name) {
        return Ok(class.into_bound(py).into_any());
    }
    let text = cx().op_name(name);
    if cx().op_def(name).is_some() {
        // The module of the dialect says so when it is imported.
        return LOAD.get(py)?.call1((text,));
    }
    let class = UNREGISTERED.get(py)?.call_method1("with_name", (text,))?;
    state::set_op_class(py, name, class.cast::<PyType>()?.clone().unbind(), false);
    Ok(class)
}

/// The number of the kind of operation that Rust declares with this name, if there is one. From now
/// on its operations are of the class, and `checks` says whether Python has something to check too.
#[pyfunction]
pub fn rust_kind(py: Python<'_>, class: Py<PyType>, name: &str, checks: bool) -> Option<u32> {
    let kind = cx().name(name);
    cx().op_def(kind)?;
    state::set_op_class(py, kind, class, checks);
    Some(kind.number())
}

/// The number of the kind of operation that has only a name.
#[pyfunction]
pub fn bare_kind(py: Python<'_>, class: Py<PyType>, name: &str, checks: bool) -> u32 {
    let kind = cx().beside().name(name);
    state::set_op_class(py, kind, class, checks);
    kind.number()
}

/// Declares a kind of operation for a class, and gives its number. Another class with the same name
/// is another kind. `defaults` are what missing properties and attributes stand for. `reads` and
/// `writes` say whether the class has a syntax of its own.
#[pyfunction]
#[pyo3(signature = (class, name, properties, defaults, traits, *, reads, writes))]
#[expect(clippy::too_many_arguments, reason = "a declaration has as many parts")]
pub fn declare_operation(
    py: Python<'_>,
    class: Py<PyType>,
    name: &str,
    properties: Vec<String>,
    defaults: Vec<(String, Bound<'_, PyAny>)>,
    traits: Vec<String>,
    reads: bool,
    writes: bool,
) -> PyResult<u32> {
    let defaults = defaults.into_iter().map(|(name, attr)| Ok((name, read_attr(&attr)?)));
    let reader = class.clone_ref(py);
    let def = OpDef {
        name: name.to_owned(),
        properties,
        defaults: defaults.collect::<PyResult<_>>()?,
        traits: traits.iter().filter_map(|name| Trait::from_name(name)).collect(),
        make: reads.then(|| -> Make { Arc::new(move |text| read_with(text, &reader)) }),
        print: writes.then(|| -> Print { Arc::new(write_with) }),
        print_is_foreign: true,
        ..OpDef::default()
    };
    let kind = state::declare(def);
    state::set_op_class(py, kind, class, true);
    Ok(kind.number())
}

/// Finds the operations of some kinds in an operation, with the arena of each.
fn find_kinds(
    py: Python<'_>,
    (arena, op): (Py<Arena>, OpId),
    kinds: &FxHashSet<OpName>,
    found: &mut Vec<(Py<Arena>, OpId)>,
) -> PyResult<()> {
    let ops = arena.get().read(py, |body| {
        let mut ops = vec![op];
        ops.extend(body.regions(op).iter().flat_map(|&region| body.ops_inside(region)));
        let about = |op: OpId| (op, body.child(op).is_some(), kinds.contains(&body.name(op)));
        ops.into_iter().map(about).filter(|about| about.1 || about.2).collect::<Vec<_>>()
    })?;
    for (op, is_function, is_asked) in ops {
        if !is_function {
            found.push((arena.clone_ref(py), op));
        } else if is_asked || arena.get().read(py, |body| holds_kinds(body.child(op), kinds))? {
            let inside = Arena::handle(&arena, py, op)?.get().home.get(py)?;
            find_kinds(py, inside, kinds, found)?;
        }
    }
    Ok(())
}

fn holds_kinds(body: Option<&Body>, kinds: &FxHashSet<OpName>) -> bool {
    let Some(body) = body else { return false };
    let all = body.regions(body.root()).iter().flat_map(|&region| body.ops_inside(region));
    let mut all = all.chain([body.root()]);
    all.any(|op| kinds.contains(&body.name(op)) || holds_kinds(body.child(op), kinds))
}

impl Operation {
    /// Python code can nest operations as deep as it likes, but the stack has an end.
    fn refuse_deep(&self, py: Python<'_>) -> PyResult<()> {
        if !lend(py, &self.home, |op| op.is_deeper_than(MAX_DEPTH))? {
            return Ok(());
        }
        let message = format!("operations are nested more than {MAX_DEPTH} levels deep");
        Err(PyRecursionError::new_err(message))
    }
    /// Where the operation is among others. For a function with an arena of its own that is the stub
    /// in the arena around it.
    pub fn place(&self, py: Python<'_>) -> PyResult<(Py<Arena>, OpId)> {
        let (arena, id) = self.home.get(py)?;
        Ok(arena.get().stub(py, id)?.unwrap_or((arena, id)))
    }
    /// Reads where the operation is among others.
    pub fn outside<T>(&self, py: Python<'_>, read: impl FnOnce(&Body, OpId) -> T) -> PyResult<T> {
        let (arena, id) = self.place(py)?;
        read_alive(py, &arena, id, read)
    }
    /// Each body that it is in, from the inside out, with the nearest operation there that is around
    /// it.
    fn bodies_around(&self, py: Python<'_>) -> PyResult<Vec<(Arc<Body>, OpId)>> {
        let mut found = Vec::new();
        let (mut arena, mut id) = self.place(py)?;
        loop {
            let body = arena.get().share(py)?;
            let Some(around) = body.parent(id) else { return Ok(found) };
            let outermost = iter::successors(Some(around), |&op| body.parent(op)).last();
            found.push((body, around));
            id = outermost.unwrap_or(around);
            (arena, id) = arena.get().stub(py, id)?.unwrap_or((arena, id));
        }
    }
    fn find_outside<J: Row>(
        &self,
        py: Python<'_>,
        find: impl Fn(&Body, OpId) -> Option<J>,
    ) -> PyResult<Option<Py<J::Handle>>> {
        let found = self.home.look(py, |spot| match spot.is_root() {
            true => None,
            false => Some(find(spot.body, spot.id).map(|id| spot.handle(py, id))),
        })?;
        let found = match found {
            Some(found) => found,
            None => {
                let (arena, id) = self.place(py)?;
                read_alive(py, &arena, id, find)?.map(|id| Wanted::New(arena, id))
            }
        };
        found.map(|wanted| wanted.get(py)).transpose()
    }
    fn map(slf: &Bound<'_, Self>, properties: bool) -> AttributeMap {
        AttributeMap { op: slf.clone().unbind(), properties }
    }
    /// The region after so many others, from the front or from the end.
    pub fn region_at(
        &self,
        py: Python<'_>,
        others: usize,
        from_end: bool,
    ) -> PyResult<Option<Py<Region>>> {
        self.home.find(py, |body, id| {
            let mut regions = body.regions(id).iter();
            let region = if from_end { regions.nth_back(others) } else { regions.nth(others) };
            region.copied()
        })
    }
    /// Whether a block is somewhere inside the operation.
    pub fn is_around(&self, py: Python<'_>, block: &Home<BlockId>) -> PyResult<bool> {
        if self.home.read(py, |body, id| body.regions(id).is_empty())? {
            return Ok(false);
        }
        let (inside, block) = block.get(py)?;
        let owner = inside.get().read(py, |body| body.owner(body.region_of(block)?))?;
        let Some(owner) = owner else { return Ok(false) };
        let (arena, this) = self.home.get(py)?;
        let Some(inner) = seen_from(py, &arena, (inside, owner))? else { return Ok(false) };
        arena.get().read(py, |body| body.encloses(this, inner))
    }
    /// Its properties or all other attributes, as a dictionary.
    pub fn attrs(&self, py: Python<'_>, properties: bool) -> PyResult<Attr> {
        self.home.read(py, |body, id| match properties {
            true => body.properties(id).unwrap_or(Attr::EMPTY),
            false => body.attrs(id),
        })
    }
    pub fn set_attrs(&self, py: Python<'_>, properties: bool, new: Attr) -> PyResult<()> {
        self.home.write(py, |body, id| match properties {
            true => body.set_properties(id, Some(new).filter(|&all| all != Attr::EMPTY)),
            false => body.set_attrs(id, new),
        })
    }
    /// Sets one of them or takes it away, and says whether there was one.
    pub fn set_attr(
        &self,
        py: Python<'_>,
        properties: bool,
        name: Str,
        value: Option<Attr>,
    ) -> PyResult<bool> {
        let old = cx().entries(self.attrs(py, properties)?);
        let others = old.iter().filter(|entry| entry.0 != name).copied();
        let new: Vec<_> = others.chain(value.map(|value| (name, value))).collect();
        let had_one = new.len() - usize::from(value.is_some()) < old.len();
        self.set_attrs(py, properties, cx().dict(new))?;
        Ok(had_one)
    }
    /// Puts the operation, which is in no block, together with what is in another arena, and gives its
    /// number there. A function goes with its own arena.
    pub fn bring(&self, py: Python<'_>, to: &Py<Arena>) -> PyResult<OpId> {
        let (arena, id) = self.home.get(py)?;
        if arena.get().is_body_of(py, id) {
            return Arena::settle(&arena, py, to);
        }
        join(py, &arena, to)?;
        Ok(self.home.get(py)?.1)
    }
}

/// Homes that end up in one arena.
struct Together(Option<Py<Arena>>);

impl Together {
    fn add<I: Row>(&mut self, py: Python<'_>, home: &Home<I>) -> PyResult<()> {
        let (arena, _) = home.get(py)?;
        match &self.0 {
            Some(first) => join(py, first, &arena),
            None => {
                self.0 = Some(arena);
                Ok(())
            }
        }
    }
    fn arena(self, py: Python<'_>) -> PyResult<Py<Arena>> {
        self.0.map_or_else(|| Arena::empty(py), |arena| Ok(current(py, &arena)))
    }
}

/// The numbers of things that are in one arena now.
fn ids<I: Row, H: std::ops::Deref<Target = Py<I::Handle>>, C: FromIterator<I>>(
    py: Python<'_>,
    handles: impl IntoIterator<Item = H>,
) -> PyResult<C> {
    handles.into_iter().map(|handle| Ok(I::home(handle.get()).get(py)?.1)).collect()
}

fn read_types(types: &Bound<'_, PyAny>) -> PyResult<SmallVec<[Type; 4]>> {
    types.try_iter()?.map(|ty| read_type(&ty?)).collect()
}

/// What an operation is made of.
struct Parts {
    kind: OpName,
    loc: Loc,
    operands: SmallVec<[Py<SSAValue>; 4]>,
    result_types: SmallVec<[Type; 4]>,
    properties: Vec<(Str, Attr)>,
    attributes: Vec<(Str, Attr)>,
    successors: SmallVec<[Py<Block>; 4]>,
    regions: SmallVec<[Py<Region>; 4]>,
}

impl Parts {
    /// Finds the arena that they all go to. Nothing can fail after this.
    fn join(&self, py: Python<'_>) -> PyResult<Py<Arena>> {
        let mut together = Together(None);
        for value in &self.operands {
            together.add(py, &value.get().home)?;
        }
        for block in &self.successors {
            together.add(py, &block.get().home)?;
        }
        for region in &self.regions {
            region.get().ensure_detached(py)?;
            together.add(py, &region.get().home)?;
        }
        together.arena(py)
    }
    /// Makes the operation that a new object stands for.
    fn make(mut self, op: &Bound<'_, Operation>) -> PyResult<()> {
        let py = op.py();
        // What it lacks stands for the same as in a text.
        cx().add_defaults(self.kind, &mut self.properties, &mut self.attributes);
        let arena = self.join(py)?;
        let mut state = OpState::new(self.kind, self.loc);
        state.operands = ids(py, &self.operands)?;
        state.successors = ids(py, &self.successors)?;
        state.regions = ids(py, &self.regions)?;
        state.results = self.result_types.into_iter().collect();
        state.properties = Some(cx().dict(self.properties)).filter(|&all| all != Attr::EMPTY);
        state.attrs = Some(cx().dict(self.attributes));
        let id = arena.get().write(py, |body| body.create(state))?;
        op.get().home.set(py, arena.clone_ref(py), id);
        Arena::keep(&arena, py, id, op.as_unbound());
        Ok(())
    }
}

/// What a constructor is given for the parts of an operation.
struct Given<'py> {
    operands: Option<Bound<'py, PyAny>>,
    result_types: Option<Bound<'py, PyAny>>,
    properties: Option<Bound<'py, PyAny>>,
    attributes: Option<Bound<'py, PyAny>>,
    successors: Option<Bound<'py, PyAny>>,
    regions: Option<Bound<'py, PyAny>>,
}

impl Given<'_> {
    /// Finds out which parts these are, or gives up if something about it isn't as usual.
    fn parts(&self, plan: &Plan) -> Option<Parts> {
        let (operands, result_types) = (self.operands.as_ref(), self.result_types.as_ref());
        let (successors, regions) = (self.successors.as_ref(), self.regions.as_ref());
        let operands = plan.operands.get().in_one_row(operands, |one| read_value(one).ok())?;
        let results = plan.results.get().in_one_row(result_types, |one| read_type(one).ok())?;
        let regions = plan.regions.get().in_one_row(regions, handle)?;
        let successors = plan.successors.get().in_one_row(successors, handle)?;
        let given = |attrs: &Option<_>| attrs.as_ref().map_or_else(|| Some(Vec::new()), read_some);
        let (mut properties, mut attributes) = (given(&self.properties)?, given(&self.attributes)?);
        for (places, sizes) in [
            (&plan.operands, &operands.1),
            (&plan.results, &results.1),
            (&plan.regions, &regions.1),
            (&plan.successors, &successors.1),
        ] {
            places.get().add_sizes(sizes, &mut properties, &mut attributes);
        }
        Some(Parts {
            kind: plan.kind,
            loc: Loc::UNKNOWN,
            operands: operands.0,
            result_types: results.0,
            properties,
            attributes,
            successors: successors.0,
            regions: regions.0,
        })
    }
}

/// The handle that an object is.
fn handle<H: PyClass>(given: &Bound<'_, PyAny>) -> Option<Py<H>> {
    Some(given.cast::<H>().ok()?.clone().unbind())
}

/// The attributes in a dictionary, without those that are `None`.
fn read_some(given: &Bound<'_, PyAny>) -> Option<Vec<(Str, Attr)>> {
    let there = given.cast::<PyDict>().ok()?.iter().filter(|(_, value)| !value.is_none());
    let read = |(name, value): (Bound<'_, PyAny>, Bound<'_, PyAny>)| {
        Some((cx().str(name.extract().ok()?), read_attr(&value).ok()?))
    };
    there.map(read).collect()
}

/// A dictionary attribute from a mapping of names to attributes.
pub fn read_dict(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    Ok(cx().dict(read_entries(given)?))
}

fn read_entries(given: &Bound<'_, PyAny>) -> PyResult<Vec<(Str, Attr)>> {
    let mut entries = Vec::new();
    if let Ok(dict) = given.cast::<PyDict>() {
        for (name, value) in dict {
            entries.push((cx().str(name.extract()?), read_attr(&value)?));
        }
    } else {
        for item in given.cast::<PyMapping>()?.items()? {
            let (name, value): (String, Bound<'_, PyAny>) = item.extract()?;
            entries.push((cx().str(&name), read_attr(&value)?));
        }
    }
    Ok(entries)
}

fn read_loc(given: Option<&Bound<'_, PyAny>>) -> PyResult<Loc> {
    let Some(given) = given.filter(|given| !given.is_none()) else { return Ok(Loc::UNKNOWN) };
    let attr = read_attr(given)?;
    match cx().location(attr) {
        Some(_) => Ok(Loc::attribute(attr)),
        None => Err(PyTypeError::new_err(format!("{} isn't a location", cx().show_attr(attr)))),
    }
}

#[pymethods]
impl Operation {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        Self { home: Home::empty(), results: OnceLock::new() }
    }
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(self.results.get())?;
        self.home.traverse(&visit)
    }

    /// Makes the operation. `kind` is the number of its declaration.
    #[pyo3(name = "_make", signature = (kind, operands, result_types, properties, attributes, location, successors, regions))]
    #[expect(clippy::too_many_arguments, reason = "an operation has as many parts")]
    fn make(
        slf: &Bound<'_, Self>,
        kind: u32,
        operands: Vec<Bound<'_, PyAny>>,
        result_types: &Bound<'_, PyAny>,
        properties: &Bound<'_, PyAny>,
        attributes: &Bound<'_, PyAny>,
        location: Option<&Bound<'_, PyAny>>,
        successors: Vec<Py<Block>>,
        regions: Vec<Py<Region>>,
    ) -> PyResult<()> {
        let parts = Parts {
            kind: cx().op_numbered(kind).ok_or_else(state::unknown_number)?,
            loc: read_loc(location)?,
            operands: operands.iter().map(read_value).collect::<PyResult<_>>()?,
            result_types: read_types(result_types)?,
            properties: read_entries(properties)?,
            attributes: read_entries(attributes)?,
            successors: successors.into(),
            regions: regions.into(),
        };
        parts.make(slf)
    }
    /// Makes the operation from what the constructor of its class is given for each place, if that is
    /// as usual. Otherwise nothing has changed, and Python has to find out what it means.
    #[pyo3(name = "_build")]
    fn build(
        slf: &Bound<'_, Self>,
        operands: Option<Bound<'_, PyAny>>,
        result_types: Option<Bound<'_, PyAny>>,
        properties: Option<Bound<'_, PyAny>>,
        attributes: Option<Bound<'_, PyAny>>,
        successors: Option<Bound<'_, PyAny>>,
        regions: Option<Bound<'_, PyAny>>,
    ) -> PyResult<bool> {
        let given = Given { operands, result_types, properties, attributes, successors, regions };
        let Some(parts) = given.parts(&*state::plan(&slf.get_type())?) else { return Ok(false) };
        parts.make(slf)?;
        slf.call_method0(intern!(slf.py(), "__post_init__"))?;
        Ok(true)
    }

    /// The full name of its kind, also for one without a declaration.
    #[getter(_full_name)]
    fn full_name(&self, py: Python<'_>) -> PyResult<&'static str> {
        Ok(cx().op_name(self.home.read(py, Body::name)?))
    }
    /// Whether it was erased.
    #[getter]
    pub fn is_erased(&self, py: Python<'_>) -> bool {
        self.home.read(py, |_, _| ()).is_err()
    }

    // ---- Operands and results -------------------------------------------------------------------

    /// The values that it uses.
    #[getter]
    fn operands(slf: &Bound<'_, Self>) -> OpOperands {
        OpOperands { op: slf.clone().unbind() }
    }
    /// An older way to say `set_operands`.
    #[setter(operands)]
    fn replace_operands(&self, py: Python<'_>, new: Vec<Bound<'_, PyAny>>) -> PyResult<()> {
        crate::names::warn(py, c"Use set_operands instead")?;
        self.set_operands(py, new)
    }
    /// Uses other values, which can be more or fewer than before.
    fn set_operands(&self, py: Python<'_>, new: Vec<Bound<'_, PyAny>>) -> PyResult<()> {
        let new = new.iter().map(read_value).collect::<PyResult<Vec<_>>>()?;
        let mut together = Together(None);
        together.add(py, &self.home)?;
        for value in &new {
            together.add(py, &value.get().home)?;
        }
        let new: Vec<ValueId> = ids(py, &new)?;
        self.home.write(py, |body, id| body.set_operands(id, &new))
    }
    /// The types of the values that it uses.
    #[getter]
    fn operand_types<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let types = self.home.read(py, |body, id| {
            body.operands(id).map(|value| body.type_of(value)).collect::<SmallVec<[_; 4]>>()
        })?;
        show_types(py, &types)
    }
    /// The values that it gives.
    #[getter]
    pub fn results(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        if let Some(results) = self.results.get() {
            return Ok(results.clone_ref(py));
        }
        let values = self.home.find_all(py, |body, id| body.results(id).collect::<Vec<_>>())?;
        let results = SSA_VALUES.get(py)?.call1((PyTuple::new(py, values)?,))?.unbind();
        Ok(self.results.get_or_init(|| results).clone_ref(py))
    }
    /// The types of the values that it gives.
    #[getter]
    fn result_types<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let types = self.home.read(py, |body, id| {
            body.results(id).map(|value| body.type_of(value)).collect::<SmallVec<[_; 2]>>()
        })?;
        show_types(py, &types)
    }

    // ---- Attributes -----------------------------------------------------------------------------

    /// The attributes that its declaration names. Changing the mapping changes the operation.
    #[getter]
    fn properties(slf: &Bound<'_, Self>) -> AttributeMap {
        Self::map(slf, true)
    }
    /// All other attributes. Changing the mapping changes the operation.
    #[getter]
    fn attributes(slf: &Bound<'_, Self>) -> AttributeMap {
        Self::map(slf, false)
    }
    #[setter(properties)]
    fn replace_properties(&self, py: Python<'_>, new: &Bound<'_, PyAny>) -> PyResult<()> {
        self.set_attrs(py, true, read_dict(new)?)
    }
    #[setter(attributes)]
    fn replace_attributes(&self, py: Python<'_>, new: &Bound<'_, PyAny>) -> PyResult<()> {
        self.set_attrs(py, false, read_dict(new)?)
    }
    /// Where it came from.
    #[getter]
    fn location(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        show_attr(py, self.home.read(py, |body, id| body.loc(id).to_attr(cx()))?)
    }
    #[setter]
    fn set_location(&self, py: Python<'_>, new: &Bound<'_, PyAny>) -> PyResult<()> {
        let new = read_loc(Some(new))?;
        self.home.write(py, |body, id| body.set_loc(id, new))
    }

    // ---- Blocks and regions ---------------------------------------------------------------------

    /// The blocks that it can jump to, as they are now.
    #[pyo3(name = "_get_successors")]
    fn get_successors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.home.find_all(py, |body, id| body.successors(id).to_vec())?)
    }
    /// Lets it jump to other blocks.
    #[pyo3(name = "_set_successors")]
    fn set_successors(&self, py: Python<'_>, new: Vec<Py<Block>>) -> PyResult<()> {
        let mut together = Together(None);
        together.add(py, &self.home)?;
        for block in &new {
            together.add(py, &block.get().home)?;
        }
        let new: Vec<BlockId> = ids(py, &new)?;
        self.home.write(py, |body, id| body.set_successors(id, &new))
    }
    /// Its regions.
    #[getter]
    fn regions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let regions = |body: &Body, id| SmallVec::<[_; 4]>::from_slice(body.regions(id));
        PyTuple::new(py, self.home.find_all(py, regions)?)
    }
    /// Adds a region that belongs to no operation yet.
    fn add_region(&self, py: Python<'_>, region: &Bound<'_, Region>) -> PyResult<()> {
        region.get().ensure_detached(py)?;
        let mut together = Together(None);
        together.add(py, &self.home)?;
        together.add(py, &region.get().home)?;
        let (_, region) = region.get().home.get(py)?;
        self.home.write(py, |body, id| body.add_region(id, region))
    }
    /// Takes away the region at an index.
    #[pyo3(name = "_detach_region_at")]
    fn detach_region_at(&self, py: Python<'_>, index: usize) -> PyResult<Py<Region>> {
        let region = self.home.find(py, |body, id| body.regions(id).get(index).copied())?;
        let region = region.ok_or_else(|| pyo3::exceptions::PyIndexError::new_err(index))?;
        region.get().home.write(py, Body::detach_region)?;
        Ok(region)
    }

    // ---- Where it is ----------------------------------------------------------------------------

    /// The block that it is in.
    #[getter]
    fn parent(&self, py: Python<'_>) -> PyResult<Option<Py<Block>>> {
        self.find_outside(py, Body::block_of)
    }
    /// The block that it is in.
    fn parent_block(&self, py: Python<'_>) -> PyResult<Option<Py<Block>>> {
        self.parent(py)
    }
    /// The region that it is in.
    fn parent_region(&self, py: Python<'_>) -> PyResult<Option<Py<Region>>> {
        self.find_outside(py, |body, id| body.region_of(body.block_of(id)?))
    }
    /// The operation around it.
    fn parent_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        self.find_outside(py, Body::parent)
    }
    /// The next operation in the block.
    #[getter]
    pub fn next_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        self.find_outside(py, Body::next)
    }
    /// The operation before it in the block.
    #[getter]
    pub fn prev_op(&self, py: Python<'_>) -> PyResult<Option<Py<Self>>> {
        self.find_outside(py, Body::previous)
    }
    /// Whether it comes before another operation in the same block.
    fn is_before_in_block(&self, py: Python<'_>, other: &Bound<'_, Self>) -> PyResult<bool> {
        let ((arena, id), (other_arena, other)) = (self.place(py)?, other.get().place(py)?);
        if !arena.is(&other_arena) {
            return Ok(false);
        }
        arena.get().read(py, |body| {
            let block = body.block_of(id);
            block.is_some() && block == body.block_of(other) && body.is_before(id, other)
        })
    }
    /// Takes it out of its block, and keeps it.
    fn detach(&self, py: Python<'_>) -> PyResult<()> {
        let (arena, id) = self.place(py)?;
        if self.outside(py, Body::block_of)?.is_none() {
            return Err(PyValueError::new_err("Cannot detach a toplevel operation."));
        }
        arena.get().write(py, |body| body.detach(id))
    }

    // ---- All of it ------------------------------------------------------------------------------

    /// Checks it as far as declarations and the parts in Rust say what has to hold, and also all in
    /// it if `nested`.
    #[pyo3(name = "_check")]
    fn check(&self, py: Python<'_>, nested: bool) -> PyResult<()> {
        let around = self.bodies_around(py)?;
        if lend(py, &self.home, uses_erased)? {
            return Err(PyValueError::new_err("Erased SSA value is used by the operation"));
        }
        if nested {
            self.refuse_deep(py)?;
        }
        let checked = lend(py, &self.home, |op| {
            let around: Vec<_> = around.iter().map(|(body, op)| body.op(*op)).collect();
            if !nested {
                return verify_alone(cx(), op, &around);
            }
            verify_in(cx(), op, &around)?;
            used_from_outside(op).map_or(Ok(()), Err)
        })?;
        checked.map_err(|problem| verify_error(py, &problem))
    }
    /// An error about it as text, which says where it is and shows it.
    #[pyo3(name = "_error_text")]
    fn error_text(&self, py: Python<'_>, message: &str) -> PyResult<String> {
        lend(py, &self.home, |op| op.error(cx(), message).render(cx()))
    }
    /// The operations in it that have something to check in Python, it among them.
    #[pyo3(name = "_checked_in_python")]
    fn checked_in_python(&self, py: Python<'_>) -> PyResult<Vec<Py<Self>>> {
        let kinds = state::checked_in_python(py);
        let mut found = Vec::new();
        if !kinds.is_empty() {
            find_kinds(py, self.home.get(py)?, &kinds, &mut found)?;
        }
        found.into_iter().map(|(arena, op)| Arena::handle(&arena, py, op)).collect()
    }
    /// Its text, with all in it, and without the end of the last line. As a part of a larger text it
    /// gets its names from a function.
    #[pyo3(name = "_text", signature = (style, names = None))]
    fn text(
        &self,
        py: Python<'_>,
        style: &Bound<'_, Style>,
        names: Option<Py<PyAny>>,
    ) -> PyResult<String> {
        self.refuse_deep(py)?;
        let options = &style.get().0;
        let Some(names) = names else {
            let write = |body: &Body, id| print_op(cx(), body.op(id), options);
            let mut text = write_all(py, &self.home, write)?;
            text.truncate(text.trim_end_matches('\n').len());
            return Ok(text);
        };
        write_part(py, &self.home, options, &names, |out, op| out.nested_op(op))
    }
    /// Copies it with all in it. The dictionaries say what stands for what, and learn what was
    /// copied.
    #[pyo3(name = "_copy", signature = (value_mapper = None, block_mapper = None, names = true))]

    fn copy(
        &self,
        py: Python<'_>,
        value_mapper: Option<Py<PyDict>>,
        block_mapper: Option<Py<PyDict>>,
        names: bool,
    ) -> PyResult<Py<Self>> {
        copy_op(py, self, &Copying { values: value_mapper, blocks: block_mapper, names })
    }
    /// Erases it with all in it. Nothing may use its results.
    #[pyo3(name = "_forget")]
    fn forget(&self, py: Python<'_>) -> PyResult<()> {
        // What was taken out of a function lives on in its arena, so that can't go with it.
        open_op(py, self)?;
        if self.home.read(py, Body::all_unused)? {
            return self.home.write(py, Body::erase);
        }
        Err(PyValueError::new_err("an operation whose results are used can't be erased"))
    }
}

/// Types as a tuple.
pub fn show_types<'py>(py: Python<'py>, types: &[Type]) -> PyResult<Bound<'py, PyTuple>> {
    let types = types.iter().map(|&ty| show_type(py, ty)).collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, types)
}
