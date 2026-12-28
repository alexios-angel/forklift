//! Which operands, results, regions and blocks of an operation belong to which name in its class.
//!
//! `AddiOp` has a name for each of its places: `lhs`, `rhs` and `result`. A place takes one thing, one
//! or none, or any number. The constructor puts what it is given for all places in one row, and a name
//! finds its part of the row again.

use std::ops::Range;

use forklift_ir::body::{Body, OpId};
use forklift_ir::data::{Attr, OpName, Str};
use pyo3::PyClass;
use pyo3::exceptions::{PyIndexError, PyKeyError, PyNotImplementedError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyList, PySlice, PyTuple, PyType};
use smallvec::SmallVec;

use crate::arena::Row;
use crate::attribute::{read_attr, show_attr};
use crate::operation::{Operation, SSA_VALUES};
use crate::state::{self, cx};

/// How many things a place takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Count {
    One,
    Optional,
    Many,
}

/// What the places are for.
#[derive(Clone, Copy)]
enum Part {
    Operands,
    Results,
    Regions,
    Successors,
}

/// The places that a class has for its operands, or for its results, regions or successors.
#[pyclass(frozen, module = "forklift._native")]
pub struct Places {
    part: Part,
    counts: Vec<Count>,
    /// The attribute that says how many things each place has, and whether it is a property. Without
    /// one, all places that can have more or less than one thing have the same number.
    sizes: Option<(Str, bool)>,
}

/// What a constructor is given for all places in one row, and how many things there are for each.
type InOneRow<T> = (SmallVec<[T; 4]>, SmallVec<[i32; 4]>);

#[pymethods]
impl Places {
    #[new]
    fn new(part: &str, counts: Vec<String>, sizes: Option<(String, bool)>) -> PyResult<Self> {
        let part = match part {
            "operand" => Part::Operands,
            "result" => Part::Results,
            "region" => Part::Regions,
            "successor" => Part::Successors,
            _ => return Err(PyValueError::new_err(format!("an operation has no {part}"))),
        };
        let count = |name: &String| match &**name {
            "one" => Ok(Count::One),
            "optional" => Ok(Count::Optional),
            "many" => Ok(Count::Many),
            _ => Err(PyValueError::new_err(format!("no place takes {name}"))),
        };
        let counts = counts.iter().map(count).collect::<PyResult<_>>()?;
        Ok(Self { part, counts, sizes: sizes.map(|(name, own)| (cx().str(&name), own)) })
    }
}

/// How many of some places can have more or less than one thing.
fn flexible(counts: &[Count]) -> usize {
    counts.iter().filter(|&&count| count != Count::One).count()
}

/// What is in a list or tuple.
fn items<'py>(given: &Bound<'py, PyAny>) -> Option<SmallVec<[Bound<'py, PyAny>; 4]>> {
    match given.cast::<PyTuple>() {
        Ok(tuple) => Some(tuple.iter().collect()),
        Err(_) => Some(given.cast::<PyList>().ok()?.iter().collect()),
    }
}

impl Places {
    /// Puts what a constructor is given in one row. It gives up unless there is a thing or a list of
    /// things for each place, and as many as the place takes.
    pub fn in_one_row<T>(
        &self,
        given: Option<&Bound<'_, PyAny>>,
        read: impl Fn(&Bound<'_, PyAny>) -> Option<T>,
    ) -> Option<InOneRow<T>> {
        let given = given.map_or_else(|| Some(SmallVec::new()), items)?;
        let (mut row, mut sizes) = (SmallVec::new(), SmallVec::<[i32; 4]>::new());
        for item in &given {
            let before = row.len();
            match items(item) {
                Some(several) => {
                    row.extend(several.iter().map(&read).collect::<Option<SmallVec<[_; 4]>>>()?);
                }
                None if item.is_none() => {}
                None => row.push(read(item)?),
            }
            // `None` stands for nothing in some places, and is wrong in others.
            if item.is_none() && self.counts.get(sizes.len()) != Some(&Count::Optional) {
                return None;
            }
            sizes.push(i32::try_from(row.len() - before).ok()?);
        }
        self.are_right(&sizes).then_some((row, sizes))
    }
    fn are_right(&self, sizes: &[i32]) -> bool {
        let fits = |(count, &size): (&Count, &i32)| match count {
            Count::One => size == 1,
            Count::Optional => size <= 1,
            Count::Many => true,
        };
        let flexible = || self.counts.iter().zip(sizes).filter(|place| *place.0 != Count::One);
        sizes.len() == self.counts.len()
            && self.counts.iter().zip(sizes).all(fits)
            && (self.sizes.is_some() || flexible().all(|place| Some(place) == flexible().next()))
    }
    /// Adds the attribute that says how many things each place has, if there is one.
    pub fn add_sizes(
        &self,
        sizes: &[i32],
        properties: &mut Vec<(Str, Attr)>,
        others: &mut Vec<(Str, Attr)>,
    ) {
        if let Some((name, is_property)) = self.sizes {
            let attrs = if is_property { properties } else { others };
            attrs.push((name, cx().i32_array(sizes)));
        }
    }
    /// Which of so many things are in a place, if there is no attribute that says it.
    fn range(&self, place: usize, all: usize) -> Range<usize> {
        let (before, total) = (flexible(&self.counts[..place]), flexible(&self.counts));
        let each = (all + total).saturating_sub(self.counts.len()) / total.max(1);
        let start = place - before + before * each;
        start..start + if self.counts[place] == Count::One { 1 } else { each }
    }
    /// Which things of an operation are in a place.
    fn range_in(&self, body: &Body, op: OpId, place: usize, all: usize) -> Option<Range<usize>> {
        let Some((name, is_property)) = self.sizes else { return Some(self.range(place, all)) };
        let attrs = if is_property { body.properties(op)? } else { body.attrs(op) };
        let (_, sizes) = cx().entries(attrs).iter().find(|entry| entry.0 == name)?;
        let sizes = cx().as_ints(*sizes)?;
        let add = |sum: usize, size: &i64| sum.checked_add(usize::try_from(*size).ok()?);
        let start = sizes.get(..place)?.iter().try_fold(0, add)?;
        Some(start..add(start, sizes.get(place)?)?)
    }
    /// What a place of an operation has: a handle, nothing, or a tuple of handles.
    fn find<J: Row>(
        &self,
        op: &Bound<'_, Operation>,
        place: usize,
        count: impl Fn(&Body, OpId) -> usize,
        nth: impl Fn(&Body, OpId, usize) -> J,
    ) -> PyResult<Py<PyAny>> {
        let py = op.py();
        let found = op.get().home.look(py, |spot| {
            let all = count(spot.body, spot.id);
            let range = self.range_in(spot.body, spot.id, place, all)?;
            let there = range.start.min(all)..range.end.min(all);
            let handles = there.clone().map(|at| spot.handle(py, nth(spot.body, spot.id, at)));
            Some((handles.collect::<SmallVec<[_; 4]>>(), there == range))
        })?;
        let wrong = || PyKeyError::new_err(self.sizes.map(|sizes| cx().text(sizes.0)));
        let (found, has_all) = found.ok_or_else(wrong)?;
        let mut found = found.into_iter().map(|wanted| wanted.get(py));
        if self.counts[place] == Count::Many {
            return self.tuple(py, &found.collect::<PyResult<SmallVec<[_; 4]>>>()?);
        }
        match found.next() {
            Some(one) => Ok(one?.into_any()),
            None if has_all => Ok(py.None()),
            None => Err(PyIndexError::new_err("the operation has nothing in this place")),
        }
    }
    fn tuple<H: PyClass>(&self, py: Python<'_>, handles: &[Py<H>]) -> PyResult<Py<PyAny>> {
        let all = PyTuple::new(py, handles)?;
        Ok(match self.part {
            Part::Operands | Part::Results => SSA_VALUES.get(py)?.call1((all,))?.unbind(),
            Part::Regions | Part::Successors => all.into_any().unbind(),
        })
    }
}

/// The name in a class for one of its places, such as `lhs`.
#[pyclass(frozen, module = "forklift._native")]
pub struct PartField {
    places: Py<Places>,
    place: usize,
}

#[pymethods]
impl PartField {
    #[new]
    fn new(places: Py<Places>, place: usize) -> PyResult<Self> {
        match place < places.get().counts.len() {
            true => Ok(Self { places, place }),
            false => Err(PyIndexError::new_err("there are fewer places")),
        }
    }
    fn __get__(
        slf: &Bound<'_, Self>,
        op: Option<&Bound<'_, PyAny>>,
        _class: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let Some(op) = op else { return Ok(slf.clone().into_any().unbind()) };
        let (op, this) = (op.cast::<Operation>()?, slf.get());
        let places = this.places.get();
        match places.part {
            Part::Operands => places.find(op, this.place, Body::operand_count, Body::operand),
            Part::Results => places.find(op, this.place, Body::result_count, Body::result),
            Part::Regions => {
                let count = |body: &Body, op| body.regions(op).len();
                places.find(op, this.place, count, |body, op, at| body.regions(op)[at])
            }
            Part::Successors => {
                let count = |body: &Body, op| body.successors(op).len();
                places.find(op, this.place, count, |body, op, at| body.successors(op)[at])
            }
        }
    }
    /// It can't be set, because an operation doesn't say which of its places have changed.
    fn __set__(&self, _op: &Bound<'_, PyAny>, _value: &Bound<'_, PyAny>) -> PyResult<()> {
        let message = "Cannot write to named operands, regions, results, or successors.";
        Err(PyNotImplementedError::new_err(message))
    }
    /// What belongs to the place in a sequence that has something for each thing in the row.
    fn index<'py>(&self, row: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
        let places = self.places.get();
        let range = places.range(self.place, row.len()?);
        match places.counts[self.place] {
            Count::Many => {
                let part =
                    PySlice::new(row.py(), range.start.cast_signed(), range.end.cast_signed(), 1);
                row.get_item(part).map(Some)
            }
            _ if range.is_empty() => Ok(None),
            _ => row.get_item(range.start).map(Some),
        }
    }
}

/// The name in a class for an attribute or property of its operations, such as `value`.
#[pyclass(frozen, module = "forklift._native")]
pub struct AttributeField {
    name: Str,
    is_property: bool,
    /// What an operation without it has, if it can be missing.
    otherwise: Option<Py<PyAny>>,
}

#[pymethods]
impl AttributeField {
    #[new]
    #[pyo3(signature = (name, *, is_property, is_optional, default))]
    fn new(name: &str, is_property: bool, is_optional: bool, default: Bound<'_, PyAny>) -> Self {
        let otherwise = is_optional.then(|| default.unbind());
        Self { name: cx().str(name), is_property, otherwise }
    }
    fn __get__(
        slf: &Bound<'_, Self>,
        op: Option<&Bound<'_, PyAny>>,
        _class: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        let Some(op) = op else { return Ok(slf.clone().into_any().unbind()) };
        let (py, this) = (op.py(), slf.get());
        let attrs = op.cast::<Operation>()?.get().attrs(py, this.is_property)?;
        match (cx().entries(attrs).iter().find(|entry| entry.0 == this.name), &this.otherwise) {
            (Some((_, attr)), _) => show_attr(py, *attr),
            (None, Some(otherwise)) => Ok(otherwise.clone_ref(py)),
            (None, None) => Err(PyKeyError::new_err(cx().text(this.name))),
        }
    }
    fn __set__(&self, op: &Bound<'_, PyAny>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let is_gone = value.is_none() && self.otherwise.is_some();
        let value = if is_gone { None } else { Some(read_attr(value)?) };
        let op = op.cast::<Operation>()?;
        op.get().set_attr(op.py(), self.is_property, self.name, value).map(drop)
    }
}

/// What the constructor of a class has to know.
pub struct Plan {
    /// The kind of operation.
    pub kind: OpName,
    pub operands: Py<Places>,
    pub results: Py<Places>,
    pub regions: Py<Places>,
    pub successors: Py<Places>,
}

impl Plan {
    /// Asks a class for it.
    pub fn of(class: &Bound<'_, PyType>) -> PyResult<Self> {
        let (kind, operands, results, regions, successors) =
            class.call_method0("_plan")?.extract::<(u32, _, _, _, _)>()?;
        let kind = cx().op_numbered(kind).ok_or_else(state::unknown_number)?;
        Ok(Self { kind, operands, results, regions, successors })
    }
}
