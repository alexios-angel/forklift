//! Reading a text piece by piece, for syntax that is written in Python.

use std::mem::take;
use std::sync::Arc;

use forklift_ir::body::{Body, OpId};
use forklift_ir::context::Context;
use forklift_ir::data::AttrData;
use forklift_ir::ids::Id as _;
use forklift_ir::location::{Checked, Diagnostic, Loc};
use forklift_ir::text::{Argument, Kind, OpReader, text_to_bytes};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyTuple, PyType};

use crate::arena::{Arena, Row, blank, join};
use crate::attribute::{read_attr, read_type, show_attr, show_type};
use crate::block::Block;
use crate::gil::Gil;
use crate::names;
use crate::operation::Operation;
use crate::region::Region;
use crate::state::{
    FromPython, Names, cx, keep_raised, parse_error, read_for, reading_for, refusal, without_python,
};
use crate::value::SSAValue;

/// Reads a text. `forklift.parser.Parser` adds to it what can be written with the rest.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Reader")]
pub struct TextReader(Gil<Option<Reading>>);

struct Reading {
    reader: Source,
    /// Where all that was read is while Python code can look at it.
    arena: Py<Arena>,
    /// Python's context, for classes that read a part of the text.
    ctx: Option<Py<PyAny>>,
}

/// What reads the text.
enum Source {
    /// A reader for all of a text, with the text's number and the context that it borrows from, which
    /// has to be dropped last.
    Own(Box<OpReader<'static>>, u32, Arc<Context>),
    /// One that is in the middle of a text, where a class reads its own syntax.
    Lent(&'static mut OpReader<'static>),
}

impl Reading {
    fn new(
        py: Python<'_>,
        known: Arc<Context>,
        ctx: Option<Py<PyAny>>,
        (text, file): (&str, &str),
    ) -> PyResult<Self> {
        let source = known.add_source(file, text);
        let mut reader = Box::new(reader_from(&known, source, 0));
        let (arena, body) = (Arena::empty(py)?, take(reader.body()));
        arena.get().write(py, |arena| *arena = body)?;
        Ok(Self { reader: Source::Own(reader, source, known), arena, ctx })
    }
    fn reader(&mut self) -> &mut OpReader<'static> {
        match &mut self.reader {
            Source::Own(reader, ..) => reader,
            Source::Lent(reader) => reader,
        }
    }
    /// Reads something, together with all that was read before.
    fn read<T>(
        &mut self,
        py: Python<'_>,
        read: impl FnOnce(&mut OpReader<'static>) -> Checked<T>,
    ) -> PyResult<T> {
        while let Some((next, by)) = self.arena.get().moved(py) {
            self.reader().follow(by);
            self.arena = next;
        }
        *self.reader().body() = self.arena.get().write(py, take)?;
        let ctx = self.ctx.as_ref().map(|ctx| ctx.clone_ref(py));
        let reader = self.reader();
        let before = reader.mark();
        let result = reading_for(ctx, || read(reader));
        if result.is_err() {
            reader.give_up(before);
        }
        let body = take(reader.body());
        self.arena.get().write(py, |arena| *arena = body)?;
        result.map_err(|problem| parse_error(py, &[*problem]))
    }
}

static PARSER: FromPython = FromPython::new("forklift.parser", "Parser");

/// Lets a class read what follows the name of an operation, and make the operation.
pub fn read_with(reader: &mut OpReader<'_>, class: &Py<PyType>) -> Checked<OpId> {
    let start = reader.text.place();
    let made = Python::attach(|py| {
        TextReader::lend(py, reader, class).map_err(|error| keep_raised(py, error))
    });
    made.or_else(|(problem, place)| {
        let place = place.unwrap_or(start);
        // What Rust has to say about an operation begins with its name already.
        if problem.starts_with("custom op '") {
            return Err(Diagnostic::error(reader.text.loc_at(place), problem));
        }
        reader.text.refuse_at(place, problem)
    })
}

/// A reader that keeps names, as xDSL does.
#[allow(unsafe_code)]
fn reader_from(known: &Arc<Context>, source: u32, at: usize) -> OpReader<'static> {
    // SAFETY: what is in an `Arc` stays at its place, `Source` keeps this one for longer than the
    // reader, and nothing in this file hands out what the reader borrows.
    let known: &'static Context = unsafe { &*Arc::as_ptr(known) };
    let mut reader = OpReader::new(known, source, at..known.source(source).text.len());
    reader.keep_name = Some(names::kept);
    reader
}

/// A reader for a parser object, which gives it back before the reader goes.
#[allow(unsafe_code)]
fn outlive(reader: &mut OpReader<'_>) -> &'static mut OpReader<'static> {
    // SAFETY: `TextReader::lend` takes the reference back before it lets anyone else use the reader,
    // and nothing in this file hands out what the reader borrows.
    unsafe { std::mem::transmute::<&mut OpReader<'_>, &'static mut OpReader<'static>>(reader) }
}

/// What Python calls a kind of token. A mark is called what it is.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Word | Kind::Keyword | Kind::IntType => "word",
        Kind::Integer => "integer",
        Kind::Float => "float",
        Kind::String => "string",
        Kind::Percent => "%",
        Kind::Caret => "^",
        Kind::Hash => "#",
        Kind::Exclamation => "!",
        Kind::At => "@",
        Kind::Mark(mark) => mark,
        Kind::End => "end",
        Kind::Error => "error",
    }
}

impl TextReader {
    /// Lets a class read a part of the text that a reader is in the middle of.
    fn lend(py: Python<'_>, reader: &mut OpReader<'_>, class: &Py<PyType>) -> PyResult<OpId> {
        let parser = blank::<Self>(PARSER.get(py)?)?;
        let (ctx, arena) = (read_for(py), Arena::lent(py, take(reader.body()))?);
        parser.setattr(py, "ctx", &ctx)?;
        let lent = Source::Lent(outlive(reader));
        let reading = Reading { reader: lent, arena: arena.clone_ref(py), ctx };
        drop(parser.get().0.borrow_mut(py).replace(reading));
        let made = class.call_method1(py, "parse", (&parser,));
        parser.get().give_back(py);
        let made = made.and_then(|op| {
            let op = op.bind(py).cast::<Operation>()?;
            if op.get().outside(py, Body::block_of)?.is_some() {
                return Err(PyValueError::new_err("`parse` gave an operation that is in a block"));
            }
            op.get().bring(py, &arena)
        });
        *reader.body() = Arena::close(&arena, py)?;
        made
    }
    /// Ends the use of a reader that is needed elsewhere again.
    fn give_back(&self, py: Python<'_>) {
        loop {
            // Another thread can be reading still. It must not have the reader any more after this.
            if let Some(mut reading) = self.0.try_borrow_mut(py) {
                drop(reading.take());
                return;
            }
            py.detach(|| std::thread::sleep(std::time::Duration::from_millis(1)));
        }
    }
    /// Uses what reads. The classes of attributes can run Python code meanwhile, which can't use it
    /// too.
    fn with<T>(
        &self,
        py: Python<'_>,
        use_it: impl FnOnce(&mut Reading) -> PyResult<T>,
    ) -> PyResult<T> {
        let fail = |message| Err(PyRuntimeError::new_err(message));
        let Some(mut reading) = self.0.try_borrow_mut(py) else {
            return fail("this parser is reading something else");
        };
        match reading.as_mut() {
            Some(reading) => use_it(reading),
            None => fail("this parser has nothing to read, or has read it already"),
        }
    }
    /// Asks about the next token, or goes past it.
    fn tokens<T>(
        &self,
        py: Python<'_>,
        ask: impl FnOnce(&mut OpReader<'static>) -> T,
    ) -> PyResult<T> {
        self.with(py, |reading| Ok(ask(reading.reader())))
    }
    /// Reads something and gives the handle for it.
    fn thing<I: Row>(
        &self,
        py: Python<'_>,
        read: impl FnOnce(&mut OpReader<'static>) -> Checked<I>,
    ) -> PyResult<Py<I::Handle>> {
        let (id, arena) =
            self.with(py, |reading| Ok((reading.read(py, read)?, reading.arena.clone_ref(py))))?;
        Arena::handle(&arena, py, id)
    }
}

#[pymethods]
impl TextReader {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        Self(Gil::new(None))
    }
    /// Begins to read. `names` is what Rust knows of the context.
    fn start(
        &self,
        py: Python<'_>,
        ctx: Option<Py<PyAny>>,
        names: &Names,
        text: &str,
        file: &str,
    ) -> PyResult<()> {
        let reading = Reading::new(py, names.context(py), ctx, (text, file))?;
        drop(self.0.borrow_mut(py).replace(reading));
        Ok(())
    }

    // ---- Tokens ---------------------------------------------------------------------------------

    /// The kind and the text of the next token, and where it begins and ends, in bytes.
    fn token(&self, py: Python<'_>) -> PyResult<(&'static str, &'static str, usize, usize)> {
        self.tokens(py, |reader| {
            let (text, start) = (reader.text.spelling(), reader.text.place());
            (kind_name(reader.text.kind()), text, start, start + text.len())
        })
    }
    /// Goes past the next token.
    fn advance(&self, py: Python<'_>) -> PyResult<()> {
        self.tokens(py, |reader| reader.text.advance())
    }
    /// Goes on at another place, where a token begins.
    fn go_to(&self, py: Python<'_>, place: usize) -> PyResult<()> {
        self.tokens(py, |reader| reader.text.go_to(place))
    }
    /// Goes past the next token if this is its text.
    fn accept(&self, py: Python<'_>, text: &str) -> PyResult<bool> {
        self.tokens(py, |reader| {
            let seen = reader.text.spelling() == text;
            if seen {
                reader.text.advance();
            }
            seen
        })
    }
    /// Goes past the next token if it is of this kind, and gives its text.
    fn accept_kind(&self, py: Python<'_>, kind: &str) -> PyResult<Option<&'static str>> {
        self.tokens(py, |reader| {
            let text = reader.text.spelling();
            let seen = kind_name(reader.text.kind()) == kind;
            if seen {
                reader.text.advance();
            }
            seen.then_some(text)
        })
    }
    /// Reads a text in quotes, or the name in `@name`, if one is next.
    fn accept_text<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let text = self.tokens(py, |reader| match reader.text.kind() {
            Kind::At => reader
                .optional_symbol_name()
                .map(|name| reader.text.context().text(name).to_owned()),
            _ => reader.text.accept_string(),
        })?;
        Ok(text.map(|text| PyBytes::new(py, &text_to_bytes(&text))))
    }
    /// The number of the text, for those who want to see more of it.
    fn text_number(&self, py: Python<'_>) -> PyResult<u32> {
        let number = |reader: &mut OpReader<'_>| reader.text.loc_at(0).in_text();
        Ok(self.tokens(py, number)?.expect("it is a place in a text").0)
    }
    /// The exception for a problem at a place, or at the next token. The part of the text that it is
    /// about ends with that token, or at another place.
    #[pyo3(signature = (message, start = None, end = None))]
    fn error(
        &self,
        py: Python<'_>,
        message: &str,
        start: Option<usize>,
        end: Option<usize>,
    ) -> PyResult<Py<PyAny>> {
        let problem = self.tokens(py, |reader| {
            let start = start.unwrap_or_else(|| reader.text.place());
            Diagnostic::error(reader.text.loc_at(start), message)
        })?;
        let length = start.zip(end).map(|(start, end)| end.saturating_sub(start));
        Ok(refusal(py, &[*problem], length)?.unbind())
    }

    // ---- What Rust reads ------------------------------------------------------------------------

    fn sees_type(&self, py: Python<'_>) -> PyResult<bool> {
        self.tokens(py, |reader| reader.text.sees_type())
    }
    fn sees_attribute(&self, py: Python<'_>) -> PyResult<bool> {
        self.tokens(py, |reader| reader.text.sees_attr())
    }
    fn read_type(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        show_type(py, self.with(py, |reading| reading.read(py, |reader| reader.text.ty()))?)
    }
    /// Reads an attribute. With a type, it is one of that type, which the text doesn't say then.
    #[pyo3(signature = (r#type = None))]
    fn read_attribute(
        &self,
        py: Python<'_>,
        r#type: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let ty = r#type.map(read_type).transpose()?;
        show_attr(py, self.with(py, |reading| reading.read(py, |reader| reader.text.attr_of(ty)))?)
    }
    /// Reads what follows `dense`, without the type if one is given.
    #[pyo3(signature = (r#type = None))]
    fn read_dense(&self, py: Python<'_>, r#type: Option<&Bound<'_, PyAny>>) -> PyResult<Py<PyAny>> {
        let ty = r#type.map(read_type).transpose()?;
        let read = |reader: &mut OpReader<'_>| reader.text.dense_elements(ty);
        show_attr(py, self.with(py, |reading| reading.read(py, read))?)
    }
    /// Reads `(d0) -> (d0 + 1)`.
    fn read_affine_map(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let read = |reader: &mut OpReader<'_>| reader.text.affine_map();
        show_attr(py, cx().map_attr(self.with(py, |reading| reading.read(py, read))?))
    }
    /// Reads `(d0) : (d0 >= 0)`.
    fn read_affine_set(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let read = |reader: &mut OpReader<'_>| reader.text.integer_set();
        show_attr(py, cx().attr(AttrData::Set(self.with(py, |reading| reading.read(py, read))?)))
    }
    /// Reads `[%i + 1, %j]`. Gives the map and the places where its symbols are named first.
    fn read_affine_map_of_values(&self, py: Python<'_>) -> PyResult<(Py<PyAny>, Vec<usize>)> {
        let read = |reader: &mut OpReader<'_>| reader.text.affine_map_of_values();
        let (map, places) = self.with(py, |reading| reading.read(py, read))?;
        Ok((show_attr(py, cx().map_attr(map))?, places))
    }
    /// Reads `{name = attribute}`.
    fn read_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let entries = self.with(py, |reading| {
            let entries = reading.read(py, |reader| reader.text.dict())?;
            let known = reading.reader().text.context();
            let named = |(name, attr)| (known.text(name).to_owned(), attr);
            Ok(entries.into_iter().map(named).collect::<Vec<_>>())
        })?;
        let dict = PyDict::new(py);
        for (name, attr) in entries {
            dict.set_item(name, show_attr(py, attr)?)?;
        }
        Ok(dict)
    }
    /// Reads `loc(...)`, if it is next.
    fn read_location(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        let read = |reading: &mut Reading| {
            let loc = reading.read(py, OpReader::trailing_loc)?;
            Ok(loc.map(|loc| loc.to_attr(reading.reader().text.context())))
        };
        self.with(py, read)?.map(|loc| show_attr(py, loc)).transpose()
    }
    /// Reads an operation, which is in no block then.
    fn read_operation(&self, py: Python<'_>) -> PyResult<Py<Operation>> {
        self.thing(py, OpReader::next_op)
    }
    /// Reads a region. The arguments of its first block can be given: where the name of each was,
    /// its type, and its location.
    fn read_region(
        &self,
        py: Python<'_>,
        arguments: Vec<(usize, Bound<'_, PyAny>, Option<Bound<'_, PyAny>>)>,
    ) -> PyResult<Py<Region>> {
        let read = |(place, ty, loc): &(usize, Bound<'_, PyAny>, Option<Bound<'_, PyAny>>)| {
            let loc = loc.as_ref().map(read_attr).transpose()?.map(Loc::attribute);
            Ok((*place, read_type(ty)?, loc))
        };
        let given = arguments.iter().map(read).collect::<PyResult<Vec<_>>>()?;
        self.thing(py, |reader| {
            let mut arguments = Vec::new();
            for (place, ty, loc) in given {
                arguments.push(Argument::new(reader.operand_at(place)?, ty, loc));
            }
            reader.region_with(&arguments, false)
        })
    }
    /// Reads the name of a block to jump to.
    fn read_successor(&self, py: Python<'_>) -> PyResult<Py<Block>> {
        self.thing(py, OpReader::successor)
    }
    /// The value whose name was at a place. If nothing gave it that name yet, another value stands
    /// in for it until then.
    fn value_at(
        &self,
        py: Python<'_>,
        place: usize,
        r#type: &Bound<'_, PyAny>,
    ) -> PyResult<Py<SSAValue>> {
        let ty = read_type(r#type)?;
        self.thing(py, |reader| {
            let name = reader.operand_at(place)?;
            reader.resolve(name, ty)
        })
    }
    /// Gives a value the name that was at a place, as the result with this number.
    fn define(
        &self,
        py: Python<'_>,
        place: usize,
        number: u32,
        value: &Bound<'_, SSAValue>,
    ) -> PyResult<()> {
        let home = &value.get().home;
        self.with(py, |reading| {
            join(py, &reading.arena, &home.get(py)?.0)?;
            let id = home.get(py)?.1;
            reading.read(py, |reader| {
                let name = reader.operand_at(place)?.with_number(number);
                reader.define(name, id)
            })
        })
    }
    /// Reads all that is left, as a module. If that is one module, it is that one.
    fn read_rest(&self, py: Python<'_>) -> PyResult<Py<Operation>> {
        let (known, source, place, ctx) = self.with(py, |reading| {
            let ctx = reading.ctx.as_ref().map(|ctx| ctx.clone_ref(py));
            let Source::Own(reader, source, known) = &mut reading.reader else {
                return Err(PyRuntimeError::new_err("this is only a part of a text"));
            };
            let place = reader.text.place();
            reader.text.go_to(known.source(*source).text.len());
            Ok((Arc::clone(known), *source, place, ctx))
        })?;
        let read = || reading_for(ctx, || reader_from(&known, source, place).module());
        let body = without_python(py, read);
        let mut body = body.map_err(|problems| parse_error(py, &problems))?;
        let (root, module) = (OpId::new(0), "builtin.module");
        if body.name(root) == known.name(module) {
            // The module around a text is one also where the context doesn't know modules.
            body.set_name(root, cx().name(module));
        }
        Arena::handle(&Arena::of_body(py, Arc::new(body))?, py, root)
    }
}
