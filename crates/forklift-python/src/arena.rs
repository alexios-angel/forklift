//! The arenas behind what Python sees, and how a handle finds what it stands for.
//!
//! In Python a thing exists before it is part of anything, so what Python makes gets an arena of its
//! own. When two things are put together, one arena takes in the other, and the handles of the
//! smaller one find their way by the note it leaves. The body of a function has an arena too: the
//! arena around it holds a stub in its place.
//!
//! An arena is only open for a moment, never while Python code can run, and always the inner one
//! before the outer one. A body that something else shares, such as a copy of it, is copied before it
//! changes.

use std::cell::RefCell;
use std::sync::Arc;

use forklift_ir::body::{BlockId, Body, OpId, OpRef, RegionId, Shift, ValueId};
use forklift_ir::ids::Id;
use pyo3::exceptions::{PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyTuple, PyType};
use pyo3::{PyClass, PyTraverseError, PyVisit, ffi};
use smallvec::SmallVec;

use crate::gil::Gil;
use crate::{ErasedError, state};

/// An arena and the handles into it.
#[pyclass(frozen, module = "forklift._native")]
pub struct Arena(Gil<Inner>);

struct Inner {
    held: Held,
    /// Whether it is the body of the operation in its first row, and of nothing else.
    is_body: bool,
    /// Whether Rust is about to go on with the numbers in it. Such an arena takes in others, and
    /// never goes into one.
    is_lent: bool,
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

/// The handles of one kind that were given out, by the number of what they stand for.
pub type Table<I> = RefCell<Vec<Option<Py<<I as Row>::Handle>>>>;

/// The handles that were given out, one for each thing, so that `is` works on them.
#[derive(Default)]
pub struct Handles {
    pub ops: Table<OpId>,
    pub values: Table<ValueId>,
    pub blocks: Table<BlockId>,
    pub regions: Table<RegionId>,
}

/// The number of something in an arena that has handles in Python.
pub trait Row: Id + Send {
    /// The class of the handles.
    type Handle: PyClass<Frozen = pyo3::pyclass::boolean_struct::True> + Sync;
    /// What errors call it.
    const WHAT: &'static str;
    /// Whether it wasn't erased.
    fn is_alive(self, body: &Body) -> bool;
    /// The new number after the arena went into another one.
    fn moved(self, by: Shift) -> Self;
    /// The handles of its kind.
    fn table(handles: &Handles) -> &Table<Self>;
    /// Makes a handle.
    fn handle(self, py: Python<'_>, arena: &Py<Arena>) -> PyResult<Py<Self::Handle>>;
    /// Where a handle keeps what it stands for.
    fn home(handle: &Self::Handle) -> &Home<Self>;
}

/// Where the thing is that a handle stands for: the arena, and the number in it. Empty until the
/// thing is made.
pub struct Home<I>(Gil<Option<(Py<Arena>, I)>>);

/// What there is to see where a handle points.
pub struct Spot<'a, I> {
    pub body: &'a Body,
    pub id: I,
    arena: &'a Py<Arena>,
    inner: &'a Inner,
}

/// The handle for something: the one that was given out before, or else what to make one for. That
/// can only be done when the arena isn't open any more.
pub enum Wanted<I: Row> {
    Known(Py<I::Handle>),
    New(Py<Arena>, I),
}

pub fn erased(what: &str) -> PyErr {
    ErasedError::new_err(format!("this {what} was erased"))
}

/// A new object of a class that Python code adds to, without what its constructor does. It is
/// `class.__new__(class)`.
#[allow(unsafe_code)]
pub fn blank<T: PyClass>(class: &Bound<'_, PyAny>) -> PyResult<Py<T>> {
    let (py, class) = (class.py(), class.cast::<PyType>()?.as_type_ptr());
    let nothing = PyTuple::empty(py);
    // SAFETY: `Py_tp_new` names a slot that holds a `newfunc` or nothing. It gets a class, which is the
    // one that it was taken from, and a tuple of arguments. It gives a new object, or null and sets an
    // exception.
    let made = unsafe {
        let new = ffi::PyType_GetSlot(class, ffi::Py_tp_new);
        let new = std::mem::transmute::<*mut std::ffi::c_void, Option<ffi::newfunc>>(new);
        let new = new.ok_or_else(|| PyTypeError::new_err("this class can't have objects"))?;
        Bound::from_owned_ptr_or_err(py, new(class, nothing.as_ptr(), std::ptr::null_mut()))?
    };
    Ok(made.cast_into::<T>()?.unbind())
}

impl<I: Row> Wanted<I> {
    pub fn get(self, py: Python<'_>) -> PyResult<Py<I::Handle>> {
        match self {
            Self::Known(handle) => Ok(handle),
            Self::New(arena, id) => Arena::handle(&arena, py, id),
        }
    }
}

impl<I: Row> Spot<'_, I> {
    /// The handle for something in the same arena.
    pub fn handle<J: Row>(&self, py: Python<'_>, id: J) -> Wanted<J> {
        match J::table(&self.inner.handles).borrow().get(id.row()) {
            Some(Some(handle)) => Wanted::Known(handle.clone_ref(py)),
            _ => Wanted::New(self.arena.clone_ref(py), id),
        }
    }
    /// Whether it is an operation with a body of its own, so that a stub in another arena says where
    /// it is.
    pub fn is_root(&self) -> bool {
        self.inner.is_body && self.id.row() == 0
    }
}

impl<I: Row> Home<I> {
    pub const fn empty() -> Self {
        Self(Gil::new(None))
    }
    pub fn new(arena: Py<Arena>, id: I) -> Self {
        Self(Gil::new(Some((arena, id))))
    }
    pub fn set(&self, py: Python<'_>, arena: Py<Arena>, id: I) {
        let old = self.0.borrow_mut(py).replace((arena, id));
        drop(old); // Now that the cell isn't open, since this may run Python code.
    }
    /// Looks at the thing. Like all that follow, this fails if it was erased. No handles can be made
    /// meanwhile.
    pub fn look<T>(&self, py: Python<'_>, look: impl FnOnce(&Spot<'_, I>) -> T) -> PyResult<T> {
        if let Some((arena, id)) = &*self.0.borrow(py) {
            let inner = &*arena.get().0.borrow(py);
            if let Some(body) = inner.here(*id)? {
                return Ok(look(&Spot { body, id: *id, arena, inner }));
            }
        }
        self.go_on(py)?;
        self.look(py, look)
    }
    /// Goes on to the arena where the thing is now, and gets the body for it.
    fn go_on(&self, py: Python<'_>) -> PyResult<()> {
        let mut home = self.0.borrow_mut(py);
        let Some((arena, id)) = home.as_mut() else {
            return Err(PyRuntimeError::new_err("the constructor of the base class wasn't called"));
        };
        while let Some((next, by)) = arena.get().moved(py) {
            (*arena, *id) = (next, id.moved(by));
        }
        arena.get().0.borrow_mut(py).fetch(py)
    }
    /// The arena, and the number in it.
    pub fn get(&self, py: Python<'_>) -> PyResult<(Py<Arena>, I)> {
        self.look(py, |spot| (spot.arena.clone_ref(py), spot.id))
    }
    /// Reads from the body.
    pub fn read<T>(&self, py: Python<'_>, read: impl FnOnce(&Body, I) -> T) -> PyResult<T> {
        self.look(py, |spot| read(spot.body, spot.id))
    }
    /// Changes the body.
    pub fn write<T>(&self, py: Python<'_>, write: impl FnOnce(&mut Body, I) -> T) -> PyResult<T> {
        let (arena, id) = self.get(py)?;
        arena.get().write(py, |body| write(body, id))
    }
    /// The handle of what a function finds.
    pub fn find<J: Row>(
        &self,
        py: Python<'_>,
        find: impl FnOnce(&Body, I) -> Option<J>,
    ) -> PyResult<Option<Py<J::Handle>>> {
        let found = self.look(py, |spot| Some(spot.handle(py, find(spot.body, spot.id)?)))?;
        found.map(|wanted| wanted.get(py)).transpose()
    }
    /// The handles of all that a function finds.
    pub fn find_all<J: Row, F: IntoIterator<Item = J>>(
        &self,
        py: Python<'_>,
        find: impl FnOnce(&Body, I) -> F,
    ) -> PyResult<SmallVec<[Py<J::Handle>; 4]>> {
        let found = self.look(py, |spot| {
            let found = find(spot.body, spot.id).into_iter();
            found.map(|id| spot.handle(py, id)).collect::<SmallVec<[_; 4]>>()
        })?;
        found.into_iter().map(|wanted| wanted.get(py)).collect()
    }
    /// Tells Python's search for garbage about the arena.
    pub fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(self.0.visited(visit).as_deref().and_then(Option::as_ref).map(|home| &home.0))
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
        Self(Gil::new(Inner { held: body, is_body, is_lent: false, outer, children, handles }))
    }
    /// An arena for a body that Rust is working on, while Python code can look at it. Rust gets it
    /// back with [`Arena::close`].
    pub fn lent(py: Python<'_>, body: Body) -> PyResult<Py<Self>> {
        let arena = Self::holding(Held::Here(Arc::new(body)), false, None);
        arena.0.borrow_mut(py).is_lent = true;
        Py::new(py, arena)
    }
    /// Takes out what is in an arena, with the bodies inside. From now on all handles into it raise
    /// an error.
    pub fn close(arena: &Py<Self>, py: Python<'_>) -> PyResult<Body> {
        gather(py, arena)?;
        let body = arena.get().write(py, std::mem::take)?;
        arena.get().end(py);
        Ok(body)
    }
    fn end(&self, py: Python<'_>) {
        let (children, handles) = {
            let mut inner = self.0.borrow_mut(py);
            inner.held = Held::Gone;
            (std::mem::take(&mut inner.children), std::mem::take(&mut inner.handles))
        };
        children.iter().for_each(|(_, child)| child.get().end(py));
        drop(handles); // Now that the arena isn't open, since this may run Python code.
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
        Ok(Arc::clone(self.0.borrow_mut(py).body(py)?))
    }
    /// The arena that took this one in, and where the things are there.
    pub fn moved(&self, py: Python<'_>) -> Option<(Py<Self>, Shift)> {
        match &self.0.borrow(py).held {
            Held::Moved(to, by) => Some((to.clone_ref(py), *by)),
            _ => None,
        }
    }
    pub fn read<T>(&self, py: Python<'_>, read: impl FnOnce(&Body) -> T) -> PyResult<T> {
        Ok(read(self.0.borrow_mut(py).body(py)?))
    }
    pub fn write<T>(&self, py: Python<'_>, write: impl FnOnce(&mut Body) -> T) -> PyResult<T> {
        let inner = &mut *self.0.borrow_mut(py);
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
        let known = |table: &Table<I>| Some(table.borrow().get(id.row())?.as_ref()?.clone_ref(py));
        if let Some(handle) = known(I::table(&arena.get().0.borrow(py).handles)) {
            return Ok(handle);
        }
        let new = id.handle(py, arena)?;
        Self::keep(arena, py, id, &new);
        Ok(new)
    }
    /// Remembers the handle of a thing.
    pub fn keep<I: Row>(arena: &Py<Self>, py: Python<'_>, id: I, handle: &Py<I::Handle>) {
        let inner = arena.get().0.borrow(py);
        let mut table = I::table(&inner.handles).borrow_mut();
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
        arena.get().0.borrow_mut(py).children.push((stub, child.clone_ref(py)));
        Ok(child)
    }
    /// The arena and the stub that stand for an operation outside, if it has a body of its own.
    pub fn stub(&self, py: Python<'_>, id: OpId) -> PyResult<Option<(Py<Self>, OpId)>> {
        if !self.is_body_of(py, id) {
            return Ok(None);
        }
        let mut inner = self.0.borrow_mut(py);
        let Some((outer, stub)) = inner.outer.as_mut() else { return Ok(None) };
        while let Some((next, by)) = outer.get().moved(py) {
            (*outer, *stub) = (next, by.op(*stub));
        }
        Ok(Some((outer.clone_ref(py), *stub)))
    }
    /// Whether the arena is the body of this operation.
    pub fn is_body_of(&self, py: Python<'_>, id: OpId) -> bool {
        id.row() == 0 && self.0.borrow(py).is_body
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
            outer.get().0.borrow_mut(py).children.retain(|(other, _)| *other != stub);
            outer.get().write(py, |body| body.erase(stub))?;
        }
        let body = arena.get().share(py)?;
        let stub = to.get().write(py, |to| to.create_stub(body))?;
        arena.get().0.borrow_mut(py).outer = Some((to.clone_ref(py), stub));
        to.get().0.borrow_mut(py).children.push((stub, arena.clone_ref(py)));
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
    /// The body, if it is here. Fails if the thing with this number was erased.
    fn here<I: Row>(&self, id: I) -> PyResult<Option<&Body>> {
        match &self.held {
            Held::Here(body) if id.is_alive(body) => Ok(Some(body)),
            Held::Here(_) | Held::Gone => Err(erased(I::WHAT)),
            Held::Outside | Held::Moved(..) => Ok(None),
        }
    }
    /// Gets the body from the stub outside, if it isn't here.
    fn fetch(&mut self, py: Python<'_>) -> PyResult<()> {
        if let Held::Outside = self.held {
            let share = |body: &Body, stub| body.is_alive(stub).then(|| body.share_child(stub))?;
            let outer = self.outer.as_ref();
            let body = outer.map(|(outer, stub)| outer.get().read(py, |body| share(body, *stub)));
            self.held = body.transpose()?.flatten().map_or(Held::Gone, Held::Here);
        }
        Ok(())
    }
    fn body(&mut self, py: Python<'_>) -> PyResult<&mut Arc<Body>> {
        self.fetch(py)?;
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
        } else if takes_in(py, (&a, depth_a), (&b, depth_b))? {
            take_in(py, &a, &b)?;
        } else {
            take_in(py, &b, &a)?;
        }
        (a, b) = (current(py, &a), current(py, &b));
    }
    Ok(())
}

/// Whether the first of two arenas takes in the second. Of two that are in nothing else, the smaller
/// one moves.
fn takes_in(py: Python<'_>, a: (&Py<Arena>, usize), b: (&Py<Arena>, usize)) -> PyResult<bool> {
    let size = |arena: &Py<Arena>| arena.get().read(py, Body::bytes);
    let is_lent = |arena: &Py<Arena>| arena.get().0.borrow(py).is_lent;
    let is_first = match (is_lent(a.0), is_lent(b.0)) {
        (false, false) if a.1 + b.1 == 0 => size(a.0)? >= size(b.0)?,
        (false, false) => a.1 > 0,
        (true, false) if b.1 == 0 => true,
        (false, true) if a.1 == 0 => false,
        _ => {
            let message = "what is being read can't be put together with parts of another module";
            return Err(PyValueError::new_err(message));
        }
    };
    Ok(is_first)
}

/// The arena around all others around this one, and how many there are.
fn outermost(py: Python<'_>, arena: &Py<Arena>) -> (Py<Arena>, usize) {
    let (mut arena, mut depth) = (arena.clone_ref(py), 0);
    loop {
        let outer = arena.get().0.borrow(py).outer.as_ref().map(|outer| outer.0.clone_ref(py));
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
    let body = std::mem::take(arena.get().0.borrow_mut(py).body(py)?);
    let take = |ops: &Table<OpId>| ops.borrow_mut().get_mut(stub.row()).and_then(Option::take);
    let root = take(&outer.get().0.borrow(py).handles.ops);
    let by = outer.get().write(py, |outer| {
        outer.put_child(stub, body);
        outer.absorb_child(stub).expect("the body was just put there")
    })?;
    outer.get().0.borrow_mut(py).children.retain(|(other, _)| *other != stub);
    drop(root); // The same handle comes back with those of the body.
    move_handles(py, &outer, arena, by);
    Ok(())
}

fn move_handles(py: Python<'_>, to: &Py<Arena>, from: &Py<Arena>, by: Shift) {
    let mut old = from.get().0.borrow_mut(py);
    let mut new = to.get().0.borrow_mut(py);
    append(&new.handles, &old.handles, by.op(OpId::new(0)));
    append(&new.handles, &old.handles, by.value(ValueId::new(0)));
    append(&new.handles, &old.handles, by.block(BlockId::new(0)));
    append(&new.handles, &old.handles, by.region(RegionId::new(0)));
    for (stub, child) in old.children.drain(..) {
        child.get().0.borrow_mut(py).outer = Some((to.clone_ref(py), by.op(stub)));
        new.children.push((by.op(stub), child));
    }
    (old.held, old.outer) = (Held::Moved(to.clone_ref(py), by), None);
}

fn append<I: Row>(to: &Handles, from: &Handles, start: I) {
    let mut from = I::table(from).borrow_mut();
    if !from.is_empty() {
        let mut to = I::table(to).borrow_mut();
        to.resize_with(start.row(), || None);
        to.append(&mut from);
    }
}

// ---- Working on all of a module -----------------------------------------------------------------

/// Gives every stub inside an arena its body back.
pub fn gather(py: Python<'_>, arena: &Py<Arena>) -> PyResult<()> {
    let children = std::mem::take(&mut arena.get().0.borrow_mut(py).children);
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
    arena.get().0.borrow_mut(py).children = children;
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

impl Handles {
    fn visit<I: Row>(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        let Ok(table) = I::table(self).try_borrow() else { return Ok(()) };
        table.iter().try_for_each(|handle| visit.call(handle))
    }
}

#[pymethods]
impl Arena {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        let Some(inner) = self.0.visited(&visit) else { return Ok(()) };
        if let Held::Moved(to, _) = &inner.held {
            visit.call(to)?;
        }
        visit.call(inner.outer.as_ref().map(|outer| &outer.0))?;
        inner.children.iter().try_for_each(|(_, child)| visit.call(child))?;
        inner.handles.visit::<OpId>(&visit)?;
        inner.handles.visit::<ValueId>(&visit)?;
        inner.handles.visit::<BlockId>(&visit)?;
        inner.handles.visit::<RegionId>(&visit)
    }
    fn __clear__(&self) {
        // They go when the arena isn't open any more, since this may run Python code.
        drop(Python::attach(|py| {
            let mut inner = self.0.borrow_mut(py);
            (std::mem::take(&mut inner.handles), std::mem::take(&mut inner.children))
        }));
    }
}
