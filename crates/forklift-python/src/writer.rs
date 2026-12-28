//! Writing a text, with the parts of it that classes in Python write.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use forklift_ir::body::{Body, OpId, OpRef};
use forklift_ir::text::{Named, PrintOptions, Printer, print_part};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use rustc_hash::FxHashMap;

use crate::arena::{Arena, Home, Row, erased, gather};
use crate::attribute::read_attr;
use crate::block::Block;
use crate::operation::Operation;
use crate::region::Region;
use crate::state::{FromPython, cx, keep_raised, raised, without_python};
use crate::value::SSAValue;

/// Lets an operation write itself through a [`Writer`].
static WRITE: FromPython = FromPython::new("forklift.printer", "write_operation");

/// What is being written, for the classes that write a part of it.
struct Writing {
    /// The arena of the outermost body, and that body as it was when the writing began.
    arena: Py<Arena>,
    body: Arc<Body>,
    /// For each body inside, by its address: the one around it, and its stub there.
    inside: OnceCell<FxHashMap<usize, (usize, OpId)>>,
}

thread_local! {
    static WRITING: RefCell<Option<Rc<Writing>>> = const { RefCell::new(None) };
}

/// Tells bodies apart.
fn address(body: &Body) -> usize {
    std::ptr::from_ref(body).addr()
}

impl Writing {
    /// The arena of a body that is being written.
    fn arena_of(&self, py: Python<'_>, body: usize) -> PyResult<Py<Arena>> {
        if body == address(&self.body) {
            return Ok(self.arena.clone_ref(py));
        }
        let inside = self.inside.get_or_init(|| {
            let mut found = FxHashMap::default();
            find_inside(&self.body, &mut found);
            found
        });
        let &(around, stub) = inside.get(&body).ok_or_else(|| erased("operation"))?;
        let op = Arena::handle(&self.arena_of(py, around)?, py, stub)?;
        Ok(op.get().home.get(py)?.0)
    }
}

fn find_inside(body: &Body, found: &mut FxHashMap<usize, (usize, OpId)>) {
    for stub in body.stubs() {
        if let Some(child) = body.child(stub) {
            found.insert(address(child), (address(body), stub));
            find_inside(child, found);
        }
    }
}

/// Lets Rust write something. It asks classes in Python for what only they know. Other threads can
/// run meanwhile, and what they change isn't seen.
pub fn write_all<I: Row>(
    py: Python<'_>,
    home: &Home<I>,
    write: impl FnOnce(&Body, I) -> String + Send,
) -> PyResult<String> {
    let (arena, id) = home.get(py)?;
    gather(py, &arena)?;
    let body = arena.get().share(py)?;
    let writing = Writing { arena, body: Arc::clone(&body), inside: OnceCell::new() };
    let text = without_python(py, move || {
        let around = WRITING.replace(Some(Rc::new(writing)));
        let text = write(&body, id);
        WRITING.set(around);
        text
    });
    raised().map_or(Ok(text), Err)
}

/// Writes a part of a larger text. A function in Python gives the names in it.
pub fn write_part<I: Row>(
    py: Python<'_>,
    home: &Home<I>,
    options: &PrintOptions,
    names: &Py<PyAny>,
    write: impl FnOnce(&mut Printer<'_>, I) + Send,
) -> PyResult<String> {
    write_all(py, home, |body, id| {
        let mut give = |body: &Body, about| given_name(names, body, about);
        print_part(cx(), body, options.clone(), &mut give, |out| write(out, id))
    })
}

/// The name of a value or a block, which Python gives.
fn given_name(names: &Py<PyAny>, body: &Body, about: Named) -> String {
    Python::attach(|py| {
        ask_name(py, names, body, about).unwrap_or_else(|error| {
            keep_raised(py, error);
            String::new()
        })
    })
}
fn ask_name(py: Python<'_>, names: &Py<PyAny>, body: &Body, about: Named) -> PyResult<String> {
    let writing = WRITING.with_borrow(Clone::clone).ok_or_else(|| erased("operation"))?;
    let arena = writing.arena_of(py, address(body))?;
    let thing = match about {
        Named::Value(value) => Arena::handle(&arena, py, value)?.into_any(),
        Named::Block(block) => Arena::handle(&arena, py, block)?.into_any(),
    };
    names.call1(py, (thing,))?.extract(py)
}

/// Lets the class of an operation write what follows its name.
pub fn write_with<'a>(out: &mut Printer<'a>, op: OpRef<'a>) {
    let Some(writing) = WRITING.with_borrow(Clone::clone) else {
        // Nobody can say which handle stands for the operation.
        return out.generic_op(op);
    };
    Python::attach(|py| {
        let op =
            writing.arena_of(py, address(op.body)).and_then(|it| Arena::handle(&it, py, op.id));
        if let Err(error) = op.and_then(|op| Writer::lend(py, out, &op)) {
            keep_raised(py, error);
        }
    });
}

/// What a class writes its part of a text through. It is only good for as long as the class writes,
/// and only on that thread.
#[pyclass(frozen, unsendable, module = "forklift._native")]
pub struct Writer(RefCell<Option<&'static mut Printer<'static>>>);

impl Writer {
    /// Lets the class of an operation write through a printer.
    #[allow(unsafe_code)]
    fn lend(py: Python<'_>, out: &mut Printer<'_>, op: &Py<Operation>) -> PyResult<()> {
        // SAFETY: the reference is taken out of the cell again before `out` can be used by anyone else,
        // and no method hands out what the printer borrows. Only this thread can open the cell, so
        // nothing has it open once the class is done.
        let lent = unsafe {
            std::mem::transmute::<&mut Printer<'_>, &'static mut Printer<'static>>(&mut *out)
        };
        let writer = Bound::new(py, Self(RefCell::new(Some(lent))))?;
        let result = WRITE.get(py)?.call1((op, &writer));
        writer.borrow().0.take();
        result.map(drop)
    }
    /// Uses the printer.
    fn with<T>(&self, write: impl FnOnce(&mut Printer<'static>) -> T) -> PyResult<T> {
        let fail = |message| Err(PyRuntimeError::new_err(message));
        match self.0.try_borrow_mut() {
            Ok(mut out) => match out.as_mut() {
                Some(out) => Ok(write(out)),
                None => fail("this printer has written all that it was made for"),
            },
            Err(_) => fail("this printer is writing something else"),
        }
    }
    /// Uses the printer for something in a body, which has to be the one that is being written.
    fn in_body<I, T>(
        &self,
        (body, id): (usize, I),
        write: impl FnOnce(&mut Printer<'static>, I) -> T,
    ) -> PyResult<T> {
        let is_here = |out: &Printer<'_>| out.body().map(address) == Some(body);
        let written = self.with(|out| is_here(out).then(|| write(out, id)))?;
        written.ok_or_else(|| PyValueError::new_err("this isn't a part of what is being written"))
    }
    /// Uses the printer for what a handle stands for.
    fn thing<I: Row, T>(
        &self,
        py: Python<'_>,
        home: &Home<I>,
        write: impl FnOnce(&mut Printer<'static>, I) -> T,
    ) -> PyResult<T> {
        self.in_body(home.look(py, |spot| (address(spot.body), spot.id))?, write)
    }
}

/// Writes a block on lines of its own, without ending the last one.
pub fn write_block(out: &mut Printer<'_>, block: forklift_ir::body::BlockId, parts: (bool, bool)) {
    let text = out.text_of(|out| out.block(block, parts.0, parts.1));
    out.text("\n");
    out.text(text.trim_end_matches('\n'));
}

#[pymethods]
impl Writer {
    /// Writes a text as it is.
    fn text(&self, text: &str) -> PyResult<()> {
        self.with(|out| out.text(text))
    }
    /// Begins a new line, as far in as the text is now.
    fn new_line(&self) -> PyResult<()> {
        self.with(|out| out.line_inside())
    }
    /// Begins the lines that follow so many spaces further in.
    fn indent(&self, by: isize) -> PyResult<()> {
        self.with(|out| out.indent(by))
    }
    /// Writes an attribute or a type.
    fn attribute(&self, attr: &Bound<'_, PyAny>) -> PyResult<()> {
        let attr = read_attr(attr)?;
        self.with(|out| out.attr(attr))
    }
    /// Writes the name of a value, and gives it without the `%`.
    fn value(&self, value: &Bound<'_, SSAValue>) -> PyResult<String> {
        self.thing(value.py(), &value.get().home, |out, value| {
            written(out, '%', |out| out.value(value))
        })
    }
    /// Writes the name of a block, and gives it without the `^`.
    fn block_name(&self, block: &Bound<'_, Block>) -> PyResult<String> {
        self.thing(block.py(), &block.get().home, |out, block| {
            written(out, '^', |out| out.block_name(block))
        })
    }
    /// Writes an operation with all in it.
    fn op(&self, op: &Bound<'_, Operation>) -> PyResult<()> {
        let (arena, id) = op.get().place(op.py())?;
        let body = arena.get().read(op.py(), address)?;
        self.in_body((body, id), |out, op| out.nested_op(op))
    }
    /// Writes what follows the name of an operation in the generic form.
    fn generic(&self, op: &Bound<'_, Operation>) -> PyResult<()> {
        self.thing(op.py(), &op.get().home, |out, op| {
            out.generic_op(out.body().expect("the operation is in it").op(op));
        })
    }
    /// Writes a region.
    fn region(
        &self,
        region: &Bound<'_, Region>,
        entry_args: bool,
        empty_block: bool,
        terminators: bool,
    ) -> PyResult<()> {
        self.thing(region.py(), &region.get().home, |out, region| {
            out.region(region, entry_args, terminators, empty_block);
        })
    }
    /// Writes a block on lines of its own.
    fn block(&self, block: &Bound<'_, Block>, head: bool, terminator: bool) -> PyResult<()> {
        self.thing(block.py(), &block.get().home, |out, block| {
            write_block(out, block, (head, terminator));
        })
    }
}

/// Writes something that begins with a mark, and gives it without the mark.
fn written(out: &mut Printer<'_>, mark: char, write: impl FnOnce(&mut Printer<'_>)) -> String {
    let text = out.text_of(write);
    out.text(&text);
    text.trim_start_matches(mark).to_owned()
}
