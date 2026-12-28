//! Types and attributes.
//!
//! In Python they are objects of the classes that xDSL has for them. Rust keeps each of them once
//! and knows it by a number. The first time that an object is used in an operation it is turned into
//! what Rust keeps, and the first time that something from Rust is looked at it gets its object.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use forklift_ir::affine::{AffineExpr, AffineMap, AffineOp, IntegerSet};
use forklift_ir::data::{Attr, AttrData, Location, Params, Sign, Str, Type, TypeData};
use forklift_ir::declare::{Condition, ParamKind, ParamSlot};
use forklift_ir::dialect::ParamDef;
use forklift_ir::float::{Float, FloatKind};
use forklift_ir::int::Int;
use forklift_ir::location::Diagnostic;
use forklift_ir::text::{bytes_to_text, parse_attr};
use num_bigint::BigInt;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyBytes, PyDict, PyList, PyMapping, PyTuple, PyType};

use crate::state::{
    self, FromPython, Names, cx, keep_raised, known_attr, known_type, prefer, read_for, remember,
};

static BUILTIN: FromPython = FromPython::new("forklift.dialects", "builtin");
static AFFINE: FromPython = FromPython::new("forklift.ir", "affine");
/// Writes a type or attribute whose class isn't one of builtin's.
static WRITE: FromPython = FromPython::new("forklift.printer", "attribute_text");
/// Makes the object for the parameters of a class.
static READ: FromPython = FromPython::new("forklift.parser", "read_parameters");
/// What classes of attributes with a type of their own have in common.
static TYPED: FromPython = FromPython::new("forklift.ir", "TypedAttribute");
/// Finds the class for what Rust declares.
static LOAD: FromPython = FromPython::new("forklift.dialects", "class_of_attribute");

/// What all attributes and types have in common: Rust's number for them.
#[pyclass(frozen, subclass, module = "forklift._native", name = "Attribute")]
#[derive(Default)]
pub struct Attribute {
    number: OnceLock<Attr>,
}

#[pymethods]
impl Attribute {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        Self::default()
    }
    fn __str__(slf: &Bound<'_, Self>) -> PyResult<String> {
        Ok(cx().show_attr(read_attr(slf.as_any())?))
    }
    /// Its text without its type.
    #[pyo3(name = "_text_without_type")]
    fn text_without_type(slf: &Bound<'_, Self>) -> PyResult<String> {
        Ok(cx().show_attr_without_type(read_attr(slf.as_any())?))
    }
    /// Two attributes of one class are equal if Rust keeps them as one.
    fn __eq__(slf: &Bound<'_, Self>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        if slf.is(other) {
            return Ok(true);
        }
        let same_class = slf.get_type().is(other.get_type());
        Ok(same_class && read_attr(slf.as_any())? == read_attr(other)?)
    }
    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<u32> {
        Ok(read_attr(slf.as_any())?.number())
    }
}

// ---- From Python to Rust ------------------------------------------------------------------------

/// Rust's number for an attribute. A type counts as the attribute that holds it.
pub fn read_attr(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let Ok(this) = given.cast::<Attribute>() else {
        let class = given.get_type();
        return Err(PyTypeError::new_err(format!("expected an Attribute, but got {class}")));
    };
    if let Some(&number) = this.get().number.get() {
        prefer(number, given);
        return Ok(number);
    }
    let class = class_name(given)?;
    let is_builtin = given.get_type().module()? == "forklift.dialects.builtin";
    let known = if is_builtin { builtin_from(&class, given)? } else { None };
    let number = known.map_or_else(|| declared_from(given), Ok)?;
    // Two classes stand for what is something else in MLIR, so they don't come back.
    if !matches!(&*class, "NoneAttr" | "BytesAttr") {
        remember(given.py(), number, given.as_unbound());
    }
    Ok(*this.get().number.get_or_init(|| number))
}

/// The attribute for an object of a class in `forklift.dialects.builtin`, except for those that MLIR
/// doesn't have.
fn builtin_from(class: &str, given: &Bound<'_, PyAny>) -> PyResult<Option<Attr>> {
    match type_from(class, given)? {
        Some(data) => Ok(Some(cx().type_attr(cx().ty(data)))),
        None => attr_from(class, given),
    }
}

/// The attribute for an object of any other class. With a number of a declaration the text is what
/// follows the name, and otherwise it is all.
fn declared_from(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let (number, is_type, text): (Option<u32>, bool, String) =
        WRITE.get(given.py())?.call1((given,))?.extract()?;
    let read = |text: &str| {
        let error = |problem: Box<Diagnostic>| PyValueError::new_err(problem.render(cx()));
        parse_attr(cx(), text).map_err(error)
    };
    let Some(definition) = number else { return read(&text) };
    if state::is_of_rust(definition, is_type) {
        return read(&(full_name(definition, is_type) + &text));
    }
    if is_type {
        let params = [Some(cx().string(&text))].into();
        return Ok(cx().type_attr(cx().ty(TypeData::Dialect { definition, params })));
    }
    // As in MLIR, the type is kept beside the attribute, and what prints it can leave it out.
    let ty = type_after(given, &text)?;
    let without = ty.map_or(&*text, |(_, at)| &text[..at]);
    let ty = ty.map(|(ty, _)| cx().type_attr(ty));
    let params = [Some(cx().string(without)), ty].into();
    Ok(cx().attr(AttrData::Dialect { definition, params }))
}

/// The type of an attribute, and where ` : TYPE` begins in its text, if it ends in that.
fn type_after(given: &Bound<'_, PyAny>, text: &str) -> PyResult<Option<(Type, usize)>> {
    if !given.is_instance(TYPED.get(given.py())?)? {
        return Ok(None);
    }
    let Some(ty) = cx().as_type(read_attr(&given.call_method0("get_type")?)?) else {
        return Ok(None);
    };
    let without = text.strip_suffix(&format!(" : {}", cx().show_type(ty)));
    Ok(without.map(|without| (ty, without.len())))
}

/// What Rust keeps for an attribute of a class with a type: the text, and the type.
fn typed_params() -> Vec<ParamSlot> {
    let slot = |name: &str, kind| ParamSlot {
        name: name.to_owned(),
        kind,
        optional: true,
        default: None,
        cpp: None,
    };
    vec![slot("text", ParamKind::String), slot("type", ParamKind::Type(Condition::ANY))]
}

/// The name of a declared type or attribute, as it is written.
fn full_name(definition: u32, is_type: bool) -> String {
    let (dialect, def) = cx().params_def(definition, is_type);
    format!("{}{}.{}", if is_type { '!' } else { '#' }, dialect.name, def.name)
}

/// The number of the type or attribute that Rust declares with this name, if there is one. From now
/// on its objects are of the class.
#[pyfunction]
pub fn rust_attribute(
    class: &Bound<'_, PyType>,
    dialect: &str,
    name: &str,
    is_type: bool,
) -> Option<u32> {
    let number = state::params_number(dialect, name, is_type)?;
    state::set_attr_class(number, is_type, class);
    Some(number)
}

/// Declares a type or attribute whose parameters Python reads and writes, and gives its number. Rust
/// keeps their text. As with operations, another class with the same name is something else.
#[pyfunction]
pub fn declare_attribute(
    py: Python<'_>,
    class: Py<PyType>,
    dialect: &str,
    name: &str,
    is_type: bool,
) -> PyResult<u32> {
    let reader = class.clone_ref(py);
    let has_type = class.bind(py).is_subclass(TYPED.get(py)?)?;
    let def = ParamDef {
        name: name.to_owned(),
        parse: Some(Arc::new(move |text, ty| {
            let start = text.place();
            let mut written = text.text_after_name()?;
            // The type comes after the attribute, and may have been read already.
            if let Some(ty) = ty.filter(|_| has_type) {
                written = Cow::Owned(format!("{written} : {}", text.context().show_type(ty)));
            }
            let names = Names::of(text.context());
            let read = Python::attach(|py| {
                let params = params_from_text(py, &reader, names, &written);
                params.map_err(|error| keep_raised(py, error))
            });
            read.or_else(|(problem, place)| {
                // With an alias written out, the places in the two texts are different.
                let place = place.filter(|_| matches!(written, Cow::Borrowed(_)));
                text.refuse_at(start + place.unwrap_or(0), problem)
            })
        })),
        print: Some(Arc::new(|out, params| out.text(params_text(params)))),
        params: if has_type { typed_params() } else { vec![] },
        typed_by: has_type.then_some(1),
        ..ParamDef::default()
    };
    Ok(state::declare_params(dialect, def, is_type, class.bind(py)))
}

/// The text that Rust keeps for parameters that Python writes.
fn params_text(params: &Params) -> &'static str {
    params.first().copied().flatten().and_then(|text| cx().as_str(text)).unwrap_or_default()
}

/// Lets Python read parameters. What it would write for them is kept, so that two spellings of one
/// attribute are the same.
fn params_from_text(
    py: Python<'_>,
    class: &Py<PyType>,
    names: Names,
    text: &str,
) -> PyResult<Params> {
    let attr = read_attr(&READ.get(py)?.call1((class, read_for(py), names, text))?)?;
    let ty = cx().as_type(attr).map(|ty| cx().type_data(ty));
    match (ty, cx().attr_data(attr)) {
        (Some(TypeData::Dialect { params, .. }), _) | (_, AttrData::Dialect { params, .. }) => {
            Ok(params.clone())
        }
        _ => Err(PyTypeError::new_err("this isn't an attribute declared in Python")),
    }
}

/// Rust's number for a type.
pub fn read_type(given: &Bound<'_, PyAny>) -> PyResult<Type> {
    let attr = read_attr(given)?;
    let problem = || PyTypeError::new_err(format!("{} isn't a type", cx().show_attr(attr)));
    cx().as_type(attr).ok_or_else(problem)
}

/// What a wrapper such as `IntAttr` or `ArrayAttr` holds, in a field of an attribute.
fn data<'py>(of: &Bound<'py, PyAny>, field: &str) -> PyResult<Bound<'py, PyAny>> {
    of.getattr(field)?.getattr("data")
}

fn class_name(of: &Bound<'_, PyAny>) -> PyResult<String> {
    of.get_type().name()?.extract()
}

/// An attribute that may be missing, which `NoneAttr` says.
fn optional(of: &Bound<'_, PyAny>, field: &str) -> PyResult<Option<Attr>> {
    let field = of.getattr(field)?;
    if class_name(&field)? == "NoneAttr" { Ok(None) } else { read_attr(&field).map(Some) }
}

fn all<T, C: FromIterator<T>>(
    items: &Bound<'_, PyAny>,
    read: impl Fn(&Bound<'_, PyAny>) -> PyResult<T>,
) -> PyResult<C> {
    items.try_iter()?.map(|item| read(&item?)).collect()
}

fn sizes(of: &Bound<'_, PyAny>) -> PyResult<Box<[i64]>> {
    all(&data(of, "shape")?, |size| size.getattr("data")?.extract())
}

fn type_from(class: &str, given: &Bound<'_, PyAny>) -> PyResult<Option<TypeData>> {
    let element = || read_type(&given.getattr("element_type")?);
    let types = |field| all(&data(given, field)?, read_type);
    Ok(Some(match class {
        "IndexType" => TypeData::Index,
        "NoneType" => TypeData::None,
        "IntegerType" => TypeData::Integer {
            width: data(given, "width")?.extract()?,
            sign: match data(given, "signedness")?.getattr("value")?.extract()? {
                0 => Sign::None,
                1 => Sign::Signed,
                _ => Sign::Unsigned,
            },
        },
        "ComplexType" => TypeData::Complex(element()?),
        "TupleType" => TypeData::Tuple(types("types")?),
        "FunctionType" => {
            TypeData::Function { inputs: types("inputs")?, results: types("outputs")? }
        }
        "VectorType" => {
            let scalable = |one: &Bound<'_, PyAny>| data(one, "value")?.is_truthy();
            let scalable = all(&data(given, "scalable_dims")?, scalable)?;
            TypeData::Vector { shape: sizes(given)?, scalable, element: element()? }
        }
        "TensorType" => TypeData::Tensor {
            shape: sizes(given)?,
            element: element()?,
            encoding: optional(given, "encoding")?,
        },
        "UnrankedTensorType" => TypeData::UnrankedTensor { element: element()? },
        "MemRefType" => {
            let shape = sizes(given)?;
            let flat = || cx().map_attr(AffineMap::identity(shape.len() as u32));
            let layout = optional(given, "layout")?.unwrap_or_else(flat);
            let space = optional(given, "memory_space")?;
            TypeData::MemRef { element: element()?, layout, space, shape }
        }
        "UnrankedMemRefType" => TypeData::UnrankedMemRef {
            element: element()?,
            space: optional(given, "memory_space")?,
        },
        _ if class.starts_with("Float") || class == "BFloat16Type" => {
            let name: String = given.getattr("name")?.extract()?;
            return Ok(FloatKind::from_name(&name).map(TypeData::Float));
        }
        _ => return Ok(None),
    }))
}

/// The text of a `StringAttr` in a field.
fn text(of: &Bound<'_, PyAny>, field: &str) -> PyResult<Str> {
    Ok(cx().str(&data(of, field)?.extract::<String>()?))
}

fn attr_from(class: &str, given: &Bound<'_, PyAny>) -> PyResult<Option<Attr>> {
    let cx = cx();
    let data = || given.getattr("data");
    let ty = || read_type(&given.getattr("type")?);
    Ok(Some(match class {
        "NoneAttr" => cx.type_attr(Type::NONE),
        "UnitAttr" => Attr::UNIT,
        "StringAttr" => cx.string(&data()?.extract::<String>()?),
        "BytesAttr" => cx.string(&bytes_to_text(data()?.cast::<PyBytes>()?.as_bytes())),
        "ArrayAttr" => cx.array(&all::<_, Vec<_>>(&data()?, read_attr)?),
        "DictionaryAttr" => dict_from(&data()?)?,
        "SymbolRefAttr" => symbol_from(given)?,
        "IntegerAttr" => {
            let value: BigInt = given.getattr("value")?.getattr("data")?.extract()?;
            cx.big_int(ty()?, &value)
        }
        "FloatAttr" => float_from(given)?,
        "DenseResourceAttr" => {
            cx.attr(AttrData::Resource { ty: ty()?, key: text(given, "resource_handle")? })
        }
        "DenseArrayBase" | "DenseIntOrFPElementsAttr" => numbers_from(class, given)?,
        "StridedLayoutAttr" => strided_from(given)?,
        "AffineMapAttr" | "AffineSetAttr" => {
            let kind: String = given.getattr("name")?.extract()?;
            let text = format!("{kind}<{}>", data()?.str()?);
            parse_attr(cx, &text).map_err(|it| PyValueError::new_err(it.render(cx)))?
        }
        _ => return location_from(class, given),
    }))
}

fn dict_from(entries: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let items = entries.cast::<PyMapping>()?.items()?;
    let entry = |item: &Bound<'_, PyAny>| {
        let (name, value): (String, Bound<'_, PyAny>) = item.extract()?;
        Ok((cx().str(&name), read_attr(&value)?))
    };
    Ok(cx().dict(all(items.as_any(), entry)?))
}

fn symbol_from(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let part = |one: &Bound<'_, PyAny>| Ok(cx().str(&one.getattr("data")?.extract::<String>()?));
    let nested = all(&data(given, "nested_references")?, part)?;
    Ok(cx().attr(AttrData::Symbol { root: text(given, "root_reference")?, nested }))
}

fn strided_from(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let size = |one: &Bound<'_, PyAny>| match &*class_name(one)? {
        "NoneAttr" => Ok(forklift_ir::data::DYNAMIC),
        _ => one.getattr("data")?.extract(),
    };
    let offset = size(&given.getattr("offset")?)?;
    Ok(cx().attr(AttrData::Strided { offset, strides: all(&data(given, "strides")?, size)? }))
}

fn float_from(given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let ty = read_type(&given.getattr("type")?)?;
    let TypeData::Float(kind) = cx().type_data(ty) else {
        return Err(PyTypeError::new_err("the type of a FloatAttr has to be a float"));
    };
    let value = Float::from_f64(*kind, data(given, "value")?.extract()?);
    Ok(cx().float_attr(ty, value))
}

fn location_from(class: &str, given: &Bound<'_, PyAny>) -> PyResult<Option<Attr>> {
    let text = |field| text(given, field);
    let inner = |field| Ok::<_, PyErr>(optional(given, field)?.unwrap_or(Attr::UNKNOWN));
    let location = match class {
        "UnknownLoc" => return Ok(Some(Attr::UNKNOWN)),
        "FileLineColLoc" => {
            let at = (data(given, "line")?.extract()?, data(given, "column")?.extract()?);
            Location::File { name: text("filename")?, start: at, end: at }
        }
        "NameLoc" => Location::Name { name: text("desc")?, child: inner("location")? },
        "CallSiteLoc" => Location::CallSite { callee: inner("callee")?, caller: inner("caller")? },
        "FusedLoc" => Location::Fused {
            parts: all(&data(given, "locations")?, read_attr)?,
            metadata: optional(given, "metadata")?,
        },
        _ => return Ok(None),
    };
    Ok(Some(cx().attr(AttrData::Location(location))))
}

/// How many bytes Python's `struct` takes for an integer: 1, 2, 4 or 8.
fn packed_size(width: u32) -> usize {
    (width.div_ceil(8) as usize).next_power_of_two()
}

/// The type of the numbers in a list: that of the parts, for complex numbers.
fn number_type(ty: Type) -> Type {
    let element = cx().scalar_type(ty);
    if let TypeData::Complex(part) = cx().type_data(element) { *part } else { element }
}

fn numbers_from(class: &str, given: &Bound<'_, PyAny>) -> PyResult<Attr> {
    let is_array = class == "DenseArrayBase";
    let ty = read_type(&given.getattr(if is_array { "elt_type" } else { "type" })?)?;
    let packed = data(given, "data")?;
    let mut bytes = packed.cast::<PyBytes>()?.as_bytes().to_vec();
    let mut size = 1;
    if let TypeData::Integer { width, .. } = cx().type_data(number_type(ty)) {
        // Python copies the sign into the bits above, and Rust has zeros there.
        let one = |one: &[u8]| Int::from_bytes(*width, one).to_bytes();
        bytes = bytes.chunks(packed_size(*width)).flat_map(one).collect();
        size = width.div_ceil(8) as usize;
    } else if let Some(width) = cx().width(number_type(ty)) {
        size = width.div_ceil(8) as usize;
    }
    if !is_array {
        return Ok(cx().dense(ty, bytes));
    }
    let count = bytes.len().checked_div(size).unwrap_or(0);
    Ok(cx().attr(AttrData::DenseArray { element: ty, count, bytes: bytes.into() }))
}

// ---- From Rust to Python ------------------------------------------------------------------------

/// Python's object for an attribute.
pub fn show_attr(py: Python<'_>, attr: Attr) -> PyResult<Py<PyAny>> {
    if let Some(known) = known_attr(py, attr) {
        return Ok(known);
    }
    if let Some(ty) = cx().as_type(attr) {
        return show_type(py, ty);
    }
    let made = match attr_object(py, attr)? {
        Some(made) => made,
        None => other_object(py, attr)?,
    };
    Ok(keep(py, attr, made))
}

/// Python's object for a type.
pub fn show_type(py: Python<'_>, ty: Type) -> PyResult<Py<PyAny>> {
    if let Some(known) = known_type(py, ty) {
        return Ok(known);
    }
    let made = match type_object(py, ty)? {
        Some(made) => made,
        None => other_object(py, cx().type_attr(ty))?,
    };
    Ok(keep(py, cx().type_attr(ty), made))
}

/// The object for anything else. If Rust declares it, there can be a class, which reads what Rust
/// writes. For what Python declares there was an object from the start.
fn other_object(py: Python<'_>, attr: Attr) -> PyResult<Bound<'_, PyAny>> {
    let text = cx().show_attr(attr);
    if let Some((definition, is_type)) = definition(attr) {
        let name = full_name(definition, is_type);
        let class = match state::attr_class(py, definition, is_type) {
            Some(class) => class.into_bound(py).into_any(),
            None => LOAD.get(py)?.call1((&name[1..], is_type))?,
        };
        if !class.is_none() {
            let params = text.strip_prefix(&name).unwrap_or_default();
            return READ.get(py)?.call1((class, py.None(), Names::of(cx()), params));
        }
    }
    BUILTIN.get(py)?.getattr("UnregisteredAttr")?.call_method1("from_text", (text,))
}

/// The number of the declaration of a type or attribute, and whether it is a type.
fn definition(attr: Attr) -> Option<(u32, bool)> {
    if let Some(ty) = cx().as_type(attr) {
        let TypeData::Dialect { definition, .. } = cx().type_data(ty) else { return None };
        return Some((*definition, true));
    }
    let AttrData::Dialect { definition, .. } = cx().attr_data(attr) else { return None };
    Some((*definition, false))
}

/// Gives a new object the number of what it was made for, so that nothing is lost on the way back.
fn keep(py: Python<'_>, attr: Attr, made: Bound<'_, PyAny>) -> Py<PyAny> {
    if let Ok(this) = made.cast::<Attribute>() {
        let _ = this.get().number.set(attr);
    }
    let made = made.unbind();
    remember(py, attr, &made);
    made
}

/// An object of a class in `forklift.dialects.builtin`.
fn make<'py>(
    py: Python<'py>,
    class: &str,
    args: impl pyo3::call::PyCallArgs<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    BUILTIN.get(py)?.getattr(class)?.call1(args)
}

/// An attribute that may be missing, which `NoneAttr` says.
fn show_optional(py: Python<'_>, attr: Option<Attr>) -> PyResult<Py<PyAny>> {
    match attr {
        Some(attr) => show_attr(py, attr),
        None => Ok(make(py, "NoneAttr", ())?.unbind()),
    }
}

fn list<'py, T: Copy>(
    py: Python<'py>,
    items: &[T],
    show: impl Fn(Python<'py>, T) -> PyResult<Py<PyAny>>,
) -> PyResult<Bound<'py, PyList>> {
    PyList::new(py, items.iter().map(|&item| show(py, item)).collect::<PyResult<Vec<_>>>()?)
}

fn type_object(py: Python<'_>, ty: Type) -> PyResult<Option<Bound<'_, PyAny>>> {
    let types = |types: &[Type]| list(py, types, show_type);
    let element = |ty: &Type| show_type(py, *ty);
    Ok(Some(match cx().type_data(ty) {
        TypeData::Index => make(py, "IndexType", ())?,
        TypeData::None => make(py, "NoneType", ())?,
        TypeData::Integer { width, sign } => {
            let sign = make(py, "Signedness", (*sign as u8,))?;
            make(py, "IntegerType", (*width, sign))?
        }
        TypeData::Float(kind) => BUILTIN.get(py)?.getattr(kind.name())?,
        TypeData::Complex(part) => make(py, "ComplexType", (element(part)?,))?,
        TypeData::Tuple(all) => make(py, "TupleType", (types(all)?,))?,
        TypeData::Function { inputs, results } => {
            let class = BUILTIN.get(py)?.getattr("FunctionType")?;
            class.call_method1("from_lists", (types(inputs)?, types(results)?))?
        }
        TypeData::Vector { .. }
        | TypeData::Tensor { .. }
        | TypeData::UnrankedTensor { .. }
        | TypeData::MemRef { .. }
        | TypeData::UnrankedMemRef { .. } => return shaped_object(py, ty).map(Some),
        TypeData::Dialect { .. } | TypeData::Token | TypeData::Opaque { .. } => return Ok(None),
    }))
}

/// The object for a type that has elements.
fn shaped_object(py: Python<'_>, ty: Type) -> PyResult<Bound<'_, PyAny>> {
    let element = show_type(py, cx().scalar_type(ty))?;
    let shape = cx().shape(ty).map(<[i64]>::to_vec);
    match cx().type_data(ty) {
        TypeData::Vector { scalable, .. } => {
            let flag = |py, one: bool| show_attr(py, if one { Attr::TRUE } else { Attr::FALSE });
            let scalable = make(py, "ArrayAttr", (list(py, scalable, flag)?,))?;
            make(py, "VectorType", (element, shape, scalable))
        }
        TypeData::Tensor { encoding, .. } => {
            make(py, "TensorType", (element, shape, show_optional(py, *encoding)?))
        }
        TypeData::MemRef { layout, space, .. } => {
            let is_flat =
                matches!(cx().attr_data(*layout), AttrData::Map(map) if map.is_identity());
            let layout = show_optional(py, (!is_flat).then_some(*layout))?;
            make(py, "MemRefType", (element, shape, layout, show_optional(py, *space)?))
        }
        TypeData::UnrankedMemRef { space, .. } => {
            make(py, "UnrankedMemRefType", (element, show_optional(py, *space)?))
        }
        _ => make(py, "UnrankedTensorType", (element,)),
    }
}

fn attr_object(py: Python<'_>, attr: Attr) -> PyResult<Option<Bound<'_, PyAny>>> {
    let cx = cx();
    let text = |text: &Str| cx.text(*text);
    Ok(Some(match cx.attr_data(attr) {
        AttrData::Unit => make(py, "UnitAttr", ())?,
        AttrData::String { text: data, ty: None } => make(py, "StringAttr", (text(data),))?,
        AttrData::Array(items) => make(py, "ArrayAttr", (list(py, items, show_attr)?,))?,
        AttrData::Dict(entries) => dict_object(py, entries)?,
        AttrData::Symbol { root, nested } => {
            let nested: Vec<_> = nested.iter().map(text).collect();
            make(py, "SymbolRefAttr", (text(root), nested))?
        }
        AttrData::Map(map) => make(py, "AffineMapAttr", (affine_map(py, map)?,))?,
        AttrData::Set(set) => make(py, "AffineSetAttr", (affine_set(py, set)?,))?,
        AttrData::Location(location) => return location_object(py, location),
        _ => return number_object(py, attr),
    }))
}

fn dict_object<'py>(py: Python<'py>, entries: &[(Str, Attr)]) -> PyResult<Bound<'py, PyAny>> {
    let dict = PyDict::new(py);
    for &(name, value) in entries {
        dict.set_item(cx().text(name), show_attr(py, value)?)?;
    }
    make(py, "DictionaryAttr", (dict,))
}

/// The object for an attribute that holds numbers.
fn number_object(py: Python<'_>, attr: Attr) -> PyResult<Option<Bound<'_, PyAny>>> {
    Ok(Some(match cx().attr_data(attr) {
        AttrData::Integer { ty, value } => {
            make(py, "IntegerAttr", (python_int(*ty, value), show_type(py, *ty)?))?
        }
        AttrData::Float { ty, .. } => {
            let value = cx().as_float(attr).map(Float::to_f64);
            make(py, "FloatAttr", (value, show_type(py, *ty)?))?
        }
        AttrData::DenseArray { element, bytes, .. } => {
            let bytes = make(py, "BytesAttr", (packed(py, *element, bytes),))?;
            make(py, "DenseArrayBase", (show_type(py, *element)?, bytes))?
        }
        AttrData::Dense { ty, bytes } => {
            let bytes = packed(py, *ty, &bytes.repeat(copies(*ty, bytes.len())));
            let bytes = make(py, "BytesAttr", (bytes,))?;
            make(py, "DenseIntOrFPElementsAttr", (show_type(py, *ty)?, bytes))?
        }
        AttrData::Strided { offset, strides } => {
            let size = |&one: &i64| (one != forklift_ir::data::DYNAMIC).then_some(one);
            let strides: Vec<_> = strides.iter().map(size).collect();
            make(py, "StridedLayoutAttr", (strides, size(offset)))?
        }
        AttrData::Resource { ty, key } => {
            let class = BUILTIN.get(py)?.getattr("DenseResourceAttr")?;
            class.call_method1("from_params", (cx().text(*key), show_type(py, *ty)?))?
        }
        _ => return Ok(None),
    }))
}

/// The value of an integer, whose top bit is a sign unless its type says otherwise.
fn python_int(ty: Type, value: &Int) -> BigInt {
    match cx().type_data(ty) {
        TypeData::Integer { sign: Sign::Unsigned, .. } => value.unsigned().into(),
        _ => value.signed(),
    }
}

/// How often the elements that are kept have to be repeated to fill the type.
fn copies(ty: Type, bytes: usize) -> usize {
    let shape = cx().shape(ty).unwrap_or_default();
    let count: usize = shape.iter().map(|&size| usize::try_from(size).unwrap_or(0)).product();
    let size = cx().element_size(cx().scalar_type(ty)).unwrap_or(1);
    if bytes == size { count } else { 1 }
}

/// Numbers in the form that Python's `struct` has them.
fn packed<'py>(py: Python<'py>, ty: Type, bytes: &[u8]) -> Bound<'py, PyBytes> {
    let TypeData::Integer { width, sign } = cx().type_data(number_type(ty)) else {
        return PyBytes::new(py, bytes);
    };
    let bits = 8 * packed_size(*width) as u32;
    let one = |one: &[u8]| {
        let value = Int::from_bytes(*width, one);
        match sign {
            Sign::Unsigned => value.zero_extend_or_cut(bits).to_bytes(),
            _ => value.sign_extend_or_cut(bits).to_bytes(),
        }
    };
    let size = width.div_ceil(8).max(1) as usize;
    PyBytes::new(py, &bytes.chunks(size).flat_map(one).collect::<Vec<_>>())
}

fn location_object<'py>(
    py: Python<'py>,
    location: &Location,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let text = |text: &Str| make(py, "StringAttr", (cx().text(*text),));
    let number = |number: u32| make(py, "IntAttr", (number,));
    Ok(Some(match location {
        Location::Unknown => make(py, "UnknownLoc", ())?,
        Location::File { name, start, end } if start == end => {
            make(py, "FileLineColLoc", (text(name)?, number(start.0)?, number(start.1)?))?
        }
        Location::File { .. } => return Ok(None),
        Location::Name { name, child } => {
            let child = show_optional(py, (*child != Attr::UNKNOWN).then_some(*child))?;
            make(py, "NameLoc", (text(name)?, child))?
        }
        Location::CallSite { callee, caller } => {
            make(py, "CallSiteLoc", (show_attr(py, *callee)?, show_attr(py, *caller)?))?
        }
        Location::Fused { parts, metadata } => {
            make(py, "FusedLoc", (list(py, parts, show_attr)?, show_optional(py, *metadata)?))?
        }
    }))
}

fn affine_map<'py>(py: Python<'py>, map: &AffineMap) -> PyResult<Bound<'py, PyAny>> {
    let results = map.results.iter().map(|one| affine_expr(py, one));
    let results = PyTuple::new(py, results.collect::<PyResult<Vec<_>>>()?)?;
    AFFINE.get(py)?.getattr("AffineMap")?.call1((map.dims, map.symbols, results))
}

/// The object for a set, whose constraints all compare something with zero.
fn affine_set<'py>(py: Python<'py>, set: &IntegerSet) -> PyResult<Bound<'py, PyAny>> {
    let class = |name| AFFINE.get(py)?.getattr(name);
    let as_it_is = [("canonicalize", false)].into_py_dict(py)?;
    let one = |(expr, equal): &(AffineExpr, bool)| {
        let kind = class("AffineConstraintKind")?.getattr(if *equal { "eq" } else { "ge" })?;
        let sides = (affine_expr(py, expr)?, affine_expr(py, &AffineExpr::Constant(0))?);
        class("AffineConstraintExpr")?.call((kind, sides.0, sides.1), Some(&as_it_is))
    };
    let constraints = set.constraints.iter().map(one).collect::<PyResult<Vec<_>>>()?;
    class("AffineSet")?.call1((set.dims, set.symbols, PyTuple::new(py, constraints)?))
}

fn affine_expr<'py>(py: Python<'py>, expr: &AffineExpr) -> PyResult<Bound<'py, PyAny>> {
    let class = |name| AFFINE.get(py)?.getattr(name);
    let (kind, both) = match expr {
        AffineExpr::Dim(at) => return class("AffineDimExpr")?.call1((*at,)),
        AffineExpr::Symbol(at) => return class("AffineSymExpr")?.call1((*at,)),
        AffineExpr::Constant(value) => return class("AffineConstantExpr")?.call1((*value,)),
        AffineExpr::Binary(kind, both) => (kind, both),
    };
    let kind = class("AffineBinaryOpKind")?.getattr(match kind {
        AffineOp::Add => "Add",
        AffineOp::Mul => "Mul",
        AffineOp::Mod => "Mod",
        AffineOp::FloorDiv => "FloorDiv",
        AffineOp::CeilDiv => "CeilDiv",
    })?;
    class("AffineBinaryOpExpr")?.call1((kind, affine_expr(py, &both.0)?, affine_expr(py, &both.1)?))
}
