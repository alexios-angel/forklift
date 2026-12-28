//! Reading a text piece by piece, for syntax that is written in Python.

use std::mem::take;
use std::sync::Arc;

use forklift_ir::body::OpId;
use forklift_ir::context::Context;
use forklift_ir::ids::Id as _;
use forklift_ir::location::{Checked, Loc};
use forklift_ir::text::{Argument, Kind, OpReader, text_to_bytes};
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyTuple};

use crate::arena::{Arena, Row, join};
use crate::attribute::{read_attr, read_type, show_attr, show_type};
use crate::block::Block;
use crate::gil::Gil;
use crate::names;
use crate::operation::Operation;
use crate::region::Region;
use crate::state::{Names, parse_error, without_python};
use crate::value::SSAValue;

/// Reads a text. `forklift.parser.Parser` adds to it what can be written with the rest.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Reader")]
pub struct TextReader(Gil<Option<Reading>>);

struct Reading {
    /// It borrows from `known`, so it has to be dropped first.
    reader: OpReader<'static>,
    known: Arc<Context>,
    source: u32,
    /// Where all that was read is while Python code can look at it.
    arena: Py<Arena>,
}

impl Reading {
    fn new(py: Python<'_>, known: Arc<Context>, text: &str, file: &str) -> PyResult<Self> {
        let source = known.add_source(file, text);
        let mut reader = reader_from(&known, source, 0);
        let (arena, body) = (Arena::empty(py)?, take(reader.body()));
        arena.get().write(py, |arena| *arena = body)?;
        Ok(Self { reader, known, source, arena })
    }
    /// Reads something, together with all that was read before.
    fn read<T>(
        &mut self,
        py: Python<'_>,
        read: impl FnOnce(&mut OpReader<'static>) -> Checked<T>,
    ) -> PyResult<T> {
        while let Some((next, by)) = self.arena.get().moved(py) {
            self.reader.follow(by);
            self.arena = next;
        }
        *self.reader.body() = self.arena.get().write(py, take)?;
        let result = read(&mut self.reader);
        if result.is_err() {
            self.reader.give_up();
        }
        let body = take(self.reader.body());
        self.arena.get().write(py, |arena| *arena = body)?;
        result.map_err(|problem| parse_error(py, &[*problem]))
    }
}

/// A reader that keeps names, as xDSL does.
#[allow(unsafe_code)]
fn reader_from(known: &Arc<Context>, source: u32, at: usize) -> OpReader<'static> {
    // SAFETY: what is in an `Arc` stays at its place, `Reading` keeps this one for longer than the
    // reader, and nothing in this file hands out what the reader borrows.
    let known: &'static Context = unsafe { &*Arc::as_ptr(known) };
    let mut reader = OpReader::new(known, source, at..known.source(source).text.len());
    reader.keep_name = Some(names::kept);
    reader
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
            None => fail("the constructor of the base class wasn't called"),
        }
    }
    /// Asks about the next token, or goes past it.
    fn tokens<T>(
        &self,
        py: Python<'_>,
        ask: impl FnOnce(&mut OpReader<'static>) -> T,
    ) -> PyResult<T> {
        self.with(py, |reading| Ok(ask(&mut reading.reader)))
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
    /// Begins to read.
    fn start(&self, py: Python<'_>, names: &Names, text: &str, file: &str) -> PyResult<()> {
        let reading = Reading::new(py, names.context(py), text, file)?;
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
    /// The exception for a problem at a place, or at the next token.
    #[pyo3(signature = (message, place = None))]
    fn error(&self, py: Python<'_>, message: &str, place: Option<usize>) -> PyResult<Py<PyAny>> {
        let problem = self.tokens(py, |reader| {
            let place = place.unwrap_or_else(|| reader.text.place());
            reader.text.refuse_at::<()>(place, message)
        })?;
        let error = problem.map_err(|problem| parse_error(py, &[*problem]));
        Ok(error.expect_err("it was just made").into_value(py).into_any())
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
    /// Reads `{name = attribute}`.
    fn read_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let entries = self.with(py, |reading| {
            let entries = reading.read(py, |reader| reader.text.dict())?;
            let named = |(name, attr)| (reading.known.text(name).to_owned(), attr);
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
            Ok(loc.map(|loc| loc.to_attr(&reading.known)))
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
        let (known, source, place) = self.with(py, |reading| {
            let place = reading.reader.text.place();
            let end = reading.known.source(reading.source).text.len();
            reading.reader.text.go_to(end);
            Ok((Arc::clone(&reading.known), reading.source, place))
        })?;
        let body = without_python(py, || reader_from(&known, source, place).module());
        let body = body.map_err(|problems| parse_error(py, &problems))?;
        Arena::handle(&Arena::of_body(py, Arc::new(body))?, py, OpId::new(0))
    }
}
