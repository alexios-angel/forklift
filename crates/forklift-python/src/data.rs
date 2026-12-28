//! The context, types and attributes.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use forklift_ir::context;
use forklift_ir::data::{self, Attr, AttrData, Sign, TypeData};
use forklift_ir::float::{Float, FloatKind};
use forklift_ir::int::Int;
use forklift_ir::location::Diagnostic;
use forklift_ir::text::{parse_attr, parse_type};
use num_bigint::BigInt;
use pyo3::IntoPyObjectExt as _;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};

use crate::{ForkliftError, wrong};

/// The error for what the library says about a module.
pub fn error(cx: &context::Context, problem: &Diagnostic) -> PyErr {
    ForkliftError::new_err(problem.render(cx))
}

/// The dialects in use, and what modules share.
#[pyclass(frozen, module = "forklift")]
#[derive(Clone)]
pub struct Context(pub Arc<context::Context>);

#[pymethods]
impl Context {
    #[new]
    #[pyo3(signature = (*, allow_unregistered = false))]
    pub fn new(allow_unregistered: bool) -> Self {
        let cx = context::Context::new(forklift_all::dialects());
        Self(Arc::new(cx.with_unregistered(allow_unregistered)))
    }
    /// Reads a type, such as `i32`.
    fn r#type(&self, text: &str) -> PyResult<Type> {
        let ty = parse_type(&self.0, text).map_err(|problem| error(&self.0, &problem))?;
        Ok(Type { cx: self.clone(), ty })
    }
    /// Reads an attribute, such as `1 : i32`.
    fn attribute(&self, text: &str) -> PyResult<Attribute> {
        let attr = parse_attr(&self.0, text).map_err(|problem| error(&self.0, &problem))?;
        Ok(Attribute { cx: self.clone(), attr })
    }
}

impl Context {
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn ty(&self, ty: data::Type) -> Type {
        Type { cx: self.clone(), ty }
    }
    pub fn attr(&self, attr: Attr) -> Attribute {
        Attribute { cx: self.clone(), attr }
    }
    /// The type that a `Type` or its text gives.
    pub fn read_type(&self, given: &Bound<'_, PyAny>) -> PyResult<data::Type> {
        if let Ok(ty) = given.cast::<Type>() {
            let ty = ty.get();
            return if self.is(&ty.cx) { Ok(ty.ty) } else { Ok(self.r#type(&ty.__str__())?.ty) };
        }
        let text = given.cast::<PyString>().map_err(|_| {
            let kind = given.get_type();
            pyo3::exceptions::PyTypeError::new_err(format!("expected a Type or str, not {kind}"))
        })?;
        Ok(self.r#type(&text.to_cow()?)?.ty)
    }
    /// The attribute that a Python value gives.
    pub fn read_attr(&self, given: &Bound<'_, PyAny>) -> PyResult<Attr> {
        let cx = &*self.0;
        if let Ok(attr) = given.cast::<Attribute>() {
            let attr = attr.get();
            let same = self.is(&attr.cx);
            return if same { Ok(attr.attr) } else { Ok(self.attribute(&attr.__str__())?.attr) };
        }
        if given.is_instance_of::<Type>() {
            return Ok(cx.type_attr(self.read_type(given)?));
        }
        if given.is_none() {
            return Ok(Attr::UNIT);
        }
        if let Ok(value) = given.cast::<PyBool>() {
            return Ok(if value.is_true() { Attr::TRUE } else { Attr::FALSE });
        }
        if given.is_instance_of::<PyInt>() {
            return Ok(cx.int(data::Type::I64, given.extract()?));
        }
        if let Ok(value) = given.cast::<PyFloat>() {
            let value = Float::from_f64(FloatKind::F64, value.value());
            return Ok(cx.float_attr(data::Type::F64, value));
        }
        if let Ok(text) = given.cast::<PyString>() {
            return Ok(cx.string(&text.to_cow()?));
        }
        if let Ok(entries) = given.cast::<PyDict>() {
            return self.read_dict(entries);
        }
        if given.is_instance_of::<PyList>() || given.is_instance_of::<PyTuple>() {
            let items = given.try_iter()?.map(|item| self.read_attr(&item?));
            return Ok(cx.array(&items.collect::<PyResult<Vec<_>>>()?));
        }
        let kind = given.get_type();
        Err(pyo3::exceptions::PyTypeError::new_err(format!("{kind} can't become an attribute")))
    }
    /// The location that an attribute gives.
    pub fn read_location(&self, given: &Attribute) -> PyResult<Attr> {
        let text = given.__str__();
        let attr = if self.is(&given.cx) { given.attr } else { self.attribute(&text)?.attr };
        match self.0.location(attr) {
            Some(_) => Ok(attr),
            None => Err(wrong(format!("{text} isn't a location"))),
        }
    }
    pub fn read_dict(&self, given: &Bound<'_, PyDict>) -> PyResult<Attr> {
        let entries = given.iter().map(|(name, value)| {
            let name = name.cast::<PyString>()?.to_cow()?.into_owned();
            Ok((self.0.str(&name), self.read_attr(&value)?))
        });
        Ok(self.0.dict(entries.collect::<PyResult<_>>()?))
    }
    /// The entries of a dictionary as a Python one.
    pub fn show_dict<'py>(&self, py: Python<'py>, dict: Attr) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for &(name, value) in self.0.entries(dict) {
            out.set_item(self.0.text(name), self.attr(value))?;
        }
        Ok(out)
    }
}

/// Types and attributes compare by number in one context, and by text across contexts.
macro_rules! same_by_text {
    ($name:ident, $field:ident) => {
        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                if self.cx.is(&other.cx) {
                    return self.$field == other.$field;
                }
                self.__str__() == other.__str__()
            }
        }
        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.__str__().hash(state);
            }
        }
    };
}

same_by_text!(Type, ty);
same_by_text!(Attribute, attr);

/// The type of a value.
#[pyclass(frozen, eq, hash, module = "forklift")]
#[derive(Clone)]
pub struct Type {
    pub cx: Context,
    pub ty: data::Type,
}

#[pymethods]
impl Type {
    fn __repr__(&self) -> String {
        format!("<Type {}>", self.__str__())
    }
    pub fn __str__(&self) -> String {
        self.cx.0.show_type(self.ty)
    }
    /// The number of bits of an integer or a float.
    #[getter]
    fn width(&self) -> Option<u32> {
        self.cx.0.width(self.ty)
    }
    /// What a vector, tensor or memref holds.
    #[getter]
    fn element_type(&self) -> Option<Self> {
        self.cx.0.element_type(self.ty).map(|ty| self.cx.ty(ty))
    }
    /// The sizes of a vector, tensor or memref; `None` for one that isn't known.
    #[getter]
    fn shape(&self) -> Option<Vec<Option<i64>>> {
        let shape = self.cx.0.shape(self.ty)?;
        Some(shape.iter().map(|&size| (size != data::DYNAMIC).then_some(size)).collect())
    }
    /// The types that a function takes.
    #[getter]
    fn inputs(&self) -> Option<Vec<Self>> {
        match self.cx.0.type_data(self.ty) {
            TypeData::Function { inputs, .. } => Some(self.all(inputs)),
            _ => None,
        }
    }
    /// The types that a function gives.
    #[getter]
    fn results(&self) -> Option<Vec<Self>> {
        match self.cx.0.type_data(self.ty) {
            TypeData::Function { results, .. } => Some(self.all(results)),
            _ => None,
        }
    }
}

impl Type {
    fn all(&self, types: &[data::Type]) -> Vec<Self> {
        types.iter().map(|&ty| self.cx.ty(ty)).collect()
    }
}

/// A constant that belongs to an operation.
#[pyclass(frozen, eq, hash, module = "forklift")]
#[derive(Clone)]
pub struct Attribute {
    pub cx: Context,
    pub attr: Attr,
}

#[pymethods]
impl Attribute {
    fn __repr__(&self) -> String {
        format!("<Attribute {}>", self.__str__())
    }
    pub fn __str__(&self) -> String {
        self.cx.0.show_attr(self.attr)
    }
    /// The type of the value, if it has one.
    #[getter]
    fn r#type(&self) -> Option<Type> {
        self.cx.0.attr_type(self.attr).map(|ty| self.cx.ty(ty))
    }
    /// The Python value: a number, text, list, dictionary or type, `None` for `unit`.
    #[getter]
    fn value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let cx = &*self.cx.0;
        match cx.attr_data(self.attr) {
            AttrData::Unit => Ok(py.None()),
            AttrData::Integer { ty, value } if *ty == data::Type::I1 => {
                value.is_one().into_py_any(py)
            }
            AttrData::Integer { ty, value } => self.number(*ty, value).into_py_any(py),
            AttrData::Float { .. } => cx.as_float(self.attr).map(Float::to_f64).into_py_any(py),
            AttrData::String { text, .. } => cx.text(*text).into_py_any(py),
            AttrData::Array(items) => {
                let items: Vec<_> = items.iter().map(|&item| self.cx.attr(item)).collect();
                items.into_py_any(py)
            }
            AttrData::Dict(_) => Ok(self.cx.show_dict(py, self.attr)?.into()),
            AttrData::Type(ty) => self.cx.ty(*ty).into_py_any(py),
            AttrData::Symbol { root, nested } if nested.is_empty() => {
                cx.text(*root).into_py_any(py)
            }
            AttrData::DenseArray { element, .. } if cx.width(*element).is_some() => {
                match cx.as_ints(self.attr) {
                    Some(values) => values.into_py_any(py),
                    None => Err(self.no_value()),
                }
            }
            _ => Err(self.no_value()),
        }
    }
}

impl Attribute {
    fn number(&self, ty: data::Type, value: &Int) -> BigInt {
        match self.cx.0.type_data(ty) {
            TypeData::Integer { sign: Sign::Unsigned, .. } => value.unsigned().into(),
            _ => value.signed(),
        }
    }
    fn no_value(&self) -> PyErr {
        wrong(format!("there is no Python value for {}; use its text", self.__str__()))
    }
}
