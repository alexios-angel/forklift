//! The arenas behind what Python sees, and how a handle finds what it stands for.
//!
//! In Python a thing exists before it is part of anything, so what Python makes gets an arena of its
//! own. When two things are put together, one arena takes in the other, and the handles of the
//! smaller one find their way by the note it leaves. The body of a function has an arena too: the
//! arena around it holds a stub in its place.
//!
//! Locks are only held for a moment, never while Python code can run, and always that of the inner
//! arena before that of the outer one. A body that something else shares, such as a copy of it, is
//! copied before it changes.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use forklift_ir::body::{BlockId, Body, OpId, OpRef, RegionId, Shift, ValueId};
use forklift_ir::ids::Id;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::{PyClass, PyTraverseError, PyVisit};

use crate::block::Block;
use crate::operation::Operation;
use crate::region::Region;
use crate::value::SSAValue;
use crate::{ErasedError, state};

/// An arena and the handles into it.
#[pyclass(frozen, module = "forklift._native")]
pub struct Arena(Mutex<Inner>);

pub struct Inner {
    held: Held,
    /// Whether it is the body of the operation in its first row, and of nothing else.
    is_body: bool,
    /// For the body of a function: the arena around it, and the stub there.
    outer: Option<(Py<Arena>, OpId)>,
    /// The arenas for the stubs in this one, as far as they were needed.
    children: Vec<(OpId, Py<Arena>)>,
    handles: Handles,
}

enum Held {
    /// The body, which the stub outside can share.
    Here(Arc<Body>),
    /// It has to be asked from the stub outside.
    Outside,
    /// All of it went into another arena.
    Moved(Py<Arena>, Shift),
    /// It was erased.
    Gone,
}

/// The handles that were given out, one for each thing, so that `is` works on them.
#[derive(Default)]
pub struct Handles {
    pub ops: Vec<Option<Py<Operation>>>,
    pub values: Vec<Option<Py<SSAValue>>>,
    pub blocks: Vec<Option<Py<Block>>>,
    pub regions: Vec<Option<Py<Region>>>,
}

/// The number of something in an arena that has handles in Python.
pub trait Row: Id {
    /// The class of the handles.
    type Handle: PyClass<Frozen = pyo3::pyclass::boolean_struct::True> + Sync;
    /// What errors call it.
    const WHAT: &'static str;
    /// Whether it wasn't erased.
    fn is_alive(self, body: &Body) -> bool;
    /// The new number after the arena went into another one.
    fn moved(self, by: Shift) -> Self;
    /// The handles of its kind.
    fn table(handles: &mut Handles) -> &mut Vec<Option<Py<Self::Handle>>>;
    /// Makes a handle.
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<Self::Handle>>;
    /// Where a handle keeps what it stands for.
    fn home(handle: &Self::Handle) -> &Home<Self>;
}

/// Where the thing is that a handle stands for: the arena, and the number in it. Empty until the
/// thing is made.
pub struct Home<I>(Mutex<Option<(Py<Arena>, I)>>);

pub fn erased(what: &str) -> PyErr {
    ErasedError::new_err(format!("this {what} was erased"))
}

/// A new object of a class that Python code adds to, without what its constructor does.
pub fn blank<T: PyClass>(class: &Bound<'_, PyAny>) -> PyResult<Py<T>> {
    Ok(class.call_method1("__new__", (class,))?.cast_into::<T>()?.unbind())
}

impl<I: Row> Home<I> {
    pub fn new(arena: Py<Arena>, id: I) -> Self {
        Self(Mutex::new(Some((arena, id))))
    }
    pub fn empty() -> Self {
        Self(Mutex::new(None))
    }
    pub fn set(&self, arena: Py<Arena>, id: I) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((arena, id));
    }
    /// Goes to the arena, and on to the one that took it in.
    fn enter<T>(&self, py: Python<'_>, go: impl FnOnce(&Py<Arena>, I) -> T) -> PyResult<T> {
        let mut home = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((arena, id)) = home.as_mut() else {
            return Err(PyRuntimeError::new_err("the constructor of the base class wasn't called"));
        };
        while let Some((next, by)) = arena.get().moved(py) {
            *id = id.moved(by);
            *arena = next;
        }
        Ok(go(arena, *id))
    }
    /// The arena, and the number in it. Like all that follow, this fails if the thing was erased.
    pub fn get(&self, py: Python<'_>) -> PyResult<(Py<Arena>, I)> {
        self.enter(py, |arena, id| read_alive(py, arena, id, |_, id| (arena.clone_ref(py), id)))?
    }
    /// Reads from the body. No handles can be made meanwhile, so the function gives numbers.
    pub fn read<T>(&self, py: Python<'_>, read: impl FnOnce(&Body, I) -> T) -> PyResult<T> {
        self.enter(py, |arena, id| read_alive(py, arena, id, read))?
    }
    /// Changes the body.
    pub fn write<T>(&self, py: Python<'_>, write: impl FnOnce(&mut Body, I) -> T) -> PyResult<T> {
        let write = |body: &mut Body, id: I| id.is_alive(body).then(|| write(body, id));
        self.enter(py, |arena, id| arena.get().write(py, |body| write(body, id)))??
            .ok_or_else(|| erased(I::WHAT))
    }
    /// The handle of what a function finds.
    pub fn find<J: Row>(
        &self,
        py: Python<'_>,
        find: impl FnOnce(&Body, I) -> Option<J>,
    ) -> PyResult<Option<Py<J::Handle>>> {
        let (arena, id) = self.enter(py, |arena, id| (arena.clone_ref(py), id))?;
        let found = read_alive(py, &arena, id, find)?;
        found.map(|id| Arena::handle(&arena, py, id)).transpose()
    }
    /// The handles of all that a function finds.
    pub fn find_all<J: Row, F: IntoIterator<Item = J>>(
        &self,
        py: Python<'_>,
        find: impl FnOnce(&Body, I) -> F,
    ) -> PyResult<Vec<Py<J::Handle>>> {
        let (arena, id) = self.enter(py, |arena, id| (arena.clone_ref(py), id))?;
        let found = read_alive(py, &arena, id, find)?;
        found.into_iter().map(|id| Arena::handle(&arena, py, id)).collect()
    }
}

/// Reads about a thing in an arena, and fails if it was erased.
pub fn read_alive<I: Row, T>(
    py: Python<'_>,
    arena: &Py<Arena>,
    id: I,
    read: impl FnOnce(&Body, I) -> T,
) -> PyResult<T> {
    let read = |body: &Body| id.is_alive(body).then(|| read(body, id));
    arena.get().read(py, read)?.ok_or_else(|| erased(I::WHAT))
}

impl Arena {
    fn holding(body: Held, is_body: bool, outer: Option<(Py<Self>, OpId)>) -> Self {
        let (children, handles) = (Vec::new(), Handles::default());
        Self(Mutex::new(Inner { held: body, is_body, outer, children, handles }))
    }
    /// An arena for things that Python makes.
    pub fn empty(py: Python<'_>) -> PyResult<Py<Self>> {
        Py::new(py, Self::holding(Held::Here(Arc::default()), false, None))
    }
    /// The arena of a body, which others may share.
    pub fn of_body(py: Python<'_>, body: Arc<Body>) -> PyResult<Py<Self>> {
        Py::new(py, Self::holding(Held::Here(body), true, None))
    }
    /// The body itself, to be read later or elsewhere.
    pub fn share(&self, py: Python<'_>) -> PyResult<Arc<Body>> {
        Ok(Arc::clone(self.lock().body(py)?))
    }
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// The arena that took this one in, and where the things are there.
    pub fn moved(&self, py: Python<'_>) -> Option<(Py<Self>, Shift)> {
        match &self.lock().held {
            Held::Moved(to, by) => Some((to.clone_ref(py), *by)),
            _ => None,
        }
    }
    pub fn read<T>(&self, py: Python<'_>, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        let mut inner = self.lock();
        Ok(read(inner.body(py)?))
    }
    pub fn write<T>(&self, py: Python<'_>, write: impl FnOnce(&mut Body) -> T) -> PyResult<T> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        if Arc::get_mut(inner.body(py)?).is_none()
            && let Some((outer, stub)) = &inner.outer
        {
            // The stub shares it. It gets the body back when the whole module is needed.
            outer.get().drop_child(py, *stub)?;
        }
        Ok(write(Arc::make_mut(inner.body(py)?)))
    }
    fn drop_child(&self, py: Python<'_>, stub: OpId) -> PyResult<()> {
        self.write(py, |body| drop(body.take_child(stub)))
    }
    /// The handle of a thing in the arena. There is only one.
    pub fn handle<I: Row>(arena: &Py<Self>, py: Python<'_>, id: I) -> PyResult<Py<I::Handle>> {
        if let Some(Some(handle)) = I::table(&mut arena.get().lock().handles).get(id.row()) {
            return Ok(handle.clone_ref(py));
        }
        let new = id.handle(py, arena)?;
        Self::keep(arena, py, id, &new);
        Ok(new)
    }
    /// Remembers the handle of a thing.
    pub fn keep<I: Row>(arena: &Py<Self>, py: Python<'_>, id: I, handle: &Py<I::Handle>) {
        let mut inner = arena.get().lock();
        let table = I::table(&mut inner.handles);
        if table.len() <= id.row() {
            table.resize_with(id.row() + 1, || None);
        }
        table[id.row()] = Some(handle.clone_ref(py));
    }
    /// The arena for the body that a stub stands for. It is asked for once, when the handle of the
    /// stub's operation is made.
    pub fn child(arena: &Py<Self>, py: Python<'_>, stub: OpId) -> PyResult<Py<Self>> {
        let outer = Some((arena.clone_ref(py), stub));
        let child = Py::new(py, Self::holding(Held::Outside, true, outer))?;
        arena.get().lock().children.push((stub, child.clone_ref(py)));
        Ok(child)
    }
    /// The arena and the stub that stand for an operation outside, if it has a body of its own.
    pub fn stub(&self, py: Python<'_>, id: OpId) -> PyResult<Option<(Py<Self>, OpId)>> {
        let mut inner = self.lock();
        let is_root = inner.is_body && id.row() == 0;
        let Some((outer, stub)) = inner.outer.as_mut().filter(|_| is_root) else { return Ok(None) };
        while let Some((next, by)) = outer.get().moved(py) {
            *stub = by.op(*stub);
            *outer = next;
        }
        Ok(Some((outer.clone_ref(py), *stub)))
    }
    /// Whether the arena is the body of this operation.
    pub fn is_body_of(&self, id: OpId) -> bool {
        self.lock().is_body && id.row() == 0
    }
    /// Makes a stub in another arena for the operation whose body this is, and gives its number.
    /// The one it had elsewhere goes.
    pub fn settle(arena: &Py<Self>, py: Python<'_>, to: &Py<Self>) -> PyResult<OpId> {
        let to = current(py, to);
        let root = OpId::new(0);
        let handle = Self::handle(arena, py, root)?;
        if let Some((outer, stub)) = arena.get().stub(py, root)? {
            if outer.is(&to) {
                return Ok(stub);
            }
            outer.get().lock().children.retain(|(other, _)| *other != stub);
            outer.get().write(py, |body| body.erase(stub))?;
        }
        let body = arena.get().share(py)?;
        let stub = to.get().write(py, |to| to.create_stub(body))?;
        arena.get().lock().outer = Some((to.clone_ref(py), stub));
        to.get().lock().children.push((stub, arena.clone_ref(py)));
        Self::keep(&to, py, stub, &handle);
        Ok(stub)
    }
}

/// The number that stands in an arena for an operation elsewhere: its own, or that of the function
/// around it.
pub fn seen_from(
    py: Python<'_>,
    arena: &Py<Arena>,
    op: (Py<Arena>, OpId),
) -> PyResult<Option<OpId>> {
    let (mut around, mut id) = op;
    while !around.is(arena) {
        let Some(outer) = around.get().stub(py, OpId::new(0))? else { return Ok(None) };
        (around, id) = outer;
    }
    Ok(Some(id))
}

impl Inner {
    /// The body, which may first have to be asked from the stub outside.
    fn body(&mut self, py: Python<'_>) -> PyResult<&mut Arc<Body>> {
        if let (Held::Outside, Some((outer, stub))) = (&self.held, &self.outer) {
            let alive = |body: &Body| body.is_alive(*stub).then(|| body.share_child(*stub))?;
            let body = outer.get().read(py, alive)?;
            self.held = body.map_or(Held::Gone, Held::Here);
        }
        match &mut self.held {
            Held::Here(body) => Ok(body),
            Held::Gone => Err(erased("operation")),
            Held::Outside | Held::Moved(..) => unreachable!("homes go on to where it moved"),
        }
    }
}

// ---- Putting arenas together --------------------------------------------------------------------

/// Makes one arena of two. Homes in both stay right.
pub fn join(py: Python<'_>, a: &Py<Arena>, b: &Py<Arena>) -> PyResult<()> {
    let (mut a, mut b) = (current(py, a), current(py, b));
    while !a.is(&b) {
        let ((top_a, depth_a), (top_b, depth_b)) = (outermost(py, &a), outermost(py, &b));
        if top_a.is(&top_b) {
            // Both are in one module, so the inner one goes back to what is around it.
            dissolve(py, if depth_a > depth_b { &a } else { &b })?;
        } else if depth_a > 0 && depth_b > 0 {
            dissolve(py, &a)?;
        } else {
            let size = |arena: &Py<Arena>| arena.get().read(py, Body::bytes);
            let into_a = depth_a > 0 || depth_b == 0 && size(&a)? >= size(&b)?;
            if into_a { take_in(py, &a, &b)? } else { take_in(py, &b, &a)? }
        }
        (a, b) = (current(py, &a), current(py, &b));
    }
    Ok(())
}

/// The arena around all others around this one, and how many there are.
fn outermost(py: Python<'_>, arena: &Py<Arena>) -> (Py<Arena>, usize) {
    let (mut arena, mut depth) = (arena.clone_ref(py), 0);
    loop {
        let outer = arena.get().lock().outer.as_ref().map(|outer| outer.0.clone_ref(py));
        let Some(outer) = outer else { return (arena, depth) };
        (arena, depth) = (current(py, &outer), depth + 1);
    }
}

/// The arena that an arena went into, or itself.
pub fn current(py: Python<'_>, arena: &Py<Arena>) -> Py<Arena> {
    let mut arena = arena.clone_ref(py);
    while let Some((next, _)) = arena.get().moved(py) {
        arena = next;
    }
    arena
}

/// Moves all that is in one arena to another.
fn take_in(py: Python<'_>, to: &Py<Arena>, from: &Py<Arena>) -> PyResult<()> {
    let body = from.get().write(py, std::mem::take)?;
    let by = to.get().write(py, |to| to.absorb(body))?;
    move_handles(py, to, from, by);
    Ok(())
}

/// Puts the body of a function back among the operations around it.
pub fn dissolve(py: Python<'_>, arena: &Py<Arena>) -> PyResult<()> {
    let Some((outer, stub)) = arena.get().stub(py, OpId::new(0))? else { return Ok(()) };
    let body = std::mem::take(arena.get().lock().body(py)?);
    let root = outer.get().lock().handles.ops.get_mut(stub.row()).and_then(Option::take);
    let by = outer.get().write(py, |outer| {
        outer.put_child(stub, body);
        outer.absorb_child(stub).expect("the body was just put there")
    })?;
    outer.get().lock().children.retain(|(other, _)| *other != stub);
    drop(root); // The same handle comes back with those of the body.
    move_handles(py, &outer, arena, by);
    Ok(())
}

fn move_handles(py: Python<'_>, to: &Py<Arena>, from: &Py<Arena>, by: Shift) {
    let mut old = from.get().lock();
    let mut new = to.get().lock();
    append(&mut new.handles, &mut old.handles, by.op(OpId::new(0)));
    append(&mut new.handles, &mut old.handles, by.value(ValueId::new(0)));
    append(&mut new.handles, &mut old.handles, by.block(BlockId::new(0)));
    append(&mut new.handles, &mut old.handles, by.region(RegionId::new(0)));
    for (stub, child) in old.children.drain(..) {
        child.get().lock().outer = Some((to.clone_ref(py), by.op(stub)));
        new.children.push((by.op(stub), child));
    }
    (old.held, old.outer) = (Held::Moved(to.clone_ref(py), by), None);
}

fn append<I: Row>(to: &mut Handles, from: &mut Handles, start: I) {
    let from = I::table(from);
    if !from.is_empty() {
        let to = I::table(to);
        to.resize_with(start.row(), || None);
        to.append(from);
    }
}

// ---- Working on all of a module -----------------------------------------------------------------

/// Gives every stub inside an arena its body back.
pub fn gather(py: Python<'_>, arena: &Py<Arena>) -> PyResult<()> {
    let children = std::mem::take(&mut arena.get().lock().children);
    for (stub, child) in &children {
        if !arena.get().read(py, |body| body.is_alive(*stub))? {
            continue;
        }
        gather(py, child)?;
        let body = child.get().share(py)?;
        if arena.get().read(py, |body| body.child(*stub).is_none())? {
            arena.get().write(py, |outer| outer.put_child(*stub, body))?;
        }
    }
    arena.get().lock().children = children;
    Ok(())
}

/// Lends an operation, with the bodies inside it, to work that only reads it. Other threads can run
/// meanwhile, and what they change isn't seen by the work.
pub fn lend<T: Send>(
    py: Python<'_>,
    op: &Home<OpId>,
    work: impl FnOnce(OpRef<'_>) -> T + Send,
) -> PyResult<T> {
    let (arena, id) = op.get(py)?;
    gather(py, &arena)?;
    let body = arena.get().share(py)?;
    Ok(state::without_python(py, || work(body.op(id))))
}

#[pymethods]
impl Arena {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        // Python can look for garbage at any moment. An arena that is in use isn't garbage.
        let Ok(inner) = self.0.try_lock() else { return Ok(()) };
        if let Held::Moved(to, _) = &inner.held {
            visit.call(to)?;
        }
        visit.call(inner.outer.as_ref().map(|outer| &outer.0))?;
        inner.children.iter().try_for_each(|(_, child)| visit.call(child))?;
        let handles = &inner.handles;
        handles.ops.iter().try_for_each(|handle| visit.call(handle))?;
        handles.values.iter().try_for_each(|handle| visit.call(handle))?;
        handles.blocks.iter().try_for_each(|handle| visit.call(handle))?;
        handles.regions.iter().try_for_each(|handle| visit.call(handle))
    }
    fn __clear__(&self) {
        let (handles, children) = {
            let mut inner = self.lock();
            (std::mem::take(&mut inner.handles), std::mem::take(&mut inner.children))
        };
        drop((handles, children));
    }
}

impl<I: Row> Home<I> {
    /// Tells Python's search for garbage about the arena.
    pub fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        let Ok(home) = self.0.try_lock() else { return Ok(()) };
        visit.call(home.as_ref().map(|home| &home.0))
    }
}
