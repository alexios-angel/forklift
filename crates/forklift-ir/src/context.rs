//! The context: the dialects in use, and everything that is kept once.

use std::any::TypeId;
use std::hash::{BuildHasher, BuildHasherDefault};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use num_bigint::BigInt;
use rustc_hash::FxHashMap;

use crate::affine::AffineMap;
use crate::data::{
    Attr, AttrData, Declared, Fill, Kind, Location, OpName, Sign, Stores, Str, Type, TypeData,
};
use crate::declare::AttrSlot;
use crate::dialect::{Dialect, OpDef, ParamDef};
use crate::float::{Float, FloatKind};
use crate::int::Int;
use crate::location::{Diagnostic, Source};
use crate::text::PrintOptions;

/// The dialects in use, and the types, attributes, names and sources that modules share.
///
/// A context says what is known by which name. What is stored once is added through `&self`, from
/// any number of threads, and is only ever added. Contexts can share it: see [`Context::beside`].
/// A copy of a context shares it too.
#[derive(Clone)]
pub struct Context {
    stores: Arc<Stores>,
    /// The numbers of the dialects, `builtin` first.
    dialects: Vec<u32>,
    ops: FxHashMap<Str, OpName>,
    /// The declared types by the names of their dialect and their own.
    types: FxHashMap<(Str, Str), u32>,
    attrs: FxHashMap<(Str, Str), u32>,
    dialect_names: FxHashMap<Str, u32>,
    /// Whether operations, types and attributes of unknown dialects are let in.
    allow_unregistered: bool,
    /// Whether errors about an operation show it.
    show_ops: bool,
    /// How errors show an operation.
    print_options: PrintOptions,
    /// What checks had to say beside errors.
    remarks: Arc<Mutex<Vec<Diagnostic>>>,
}

impl Context {
    /// A context with these dialects, and `builtin`.
    #[must_use]
    pub fn new(dialects: Vec<Dialect>) -> Self {
        let mut cx = Self::over(Arc::default());
        for data in Type::fixed() {
            cx.ty(data);
        }
        for data in Attr::fixed() {
            cx.attr(data);
        }
        cx.load(crate::builtin::dialect());
        for dialect in dialects {
            cx.load(dialect);
        }
        cx
    }
    /// A context that shares what is stored with this one, and knows no dialect yet. Types,
    /// attributes and operations made with one of them mean the same to the other.
    #[must_use]
    pub fn beside(&self) -> Self {
        Self::over(Arc::clone(&self.stores))
    }
    fn over(stores: Arc<Stores>) -> Self {
        Self {
            stores,
            dialects: Vec::new(),
            ops: FxHashMap::default(),
            types: FxHashMap::default(),
            attrs: FxHashMap::default(),
            dialect_names: FxHashMap::default(),
            allow_unregistered: false,
            show_ops: false,
            print_options: PrintOptions::default(),
            remarks: Arc::default(),
        }
    }
    /// Keeps something that a check has to say about code that isn't wrong.
    pub fn remark(&self, remark: Diagnostic) {
        self.remarks.lock().unwrap_or_else(PoisonError::into_inner).push(remark);
    }
    /// Takes what was said since the last time, for whoever shows it.
    #[must_use]
    pub fn take_remarks(&self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.remarks.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// Adds a dialect, and gives its number.
    pub fn load(&mut self, dialect: Dialect) -> u32 {
        let number = self.stores.dialects.add(dialect);
        self.know(number);
        self.find_defaults(number);
        number
    }
    /// Makes the dialect with this number known here, by the name it has. Its number comes from
    /// [`Context::load`], maybe of another context that shares what is stored.
    pub fn know(&mut self, number: u32) {
        let stores = Arc::clone(&self.stores);
        let dialect = stores.dialects.get(number);
        let name = self.str(&dialect.name);
        self.dialects.push(number);
        self.dialect_names.entry(name).or_insert(number);
        for (op, place) in dialect.ops.iter().zip(0..) {
            let kind = self.kind(self.str(&op.name), Some((number, place)));
            self.know_op(kind);
        }
        for (ty, place) in dialect.types.iter().zip(0..) {
            let definition = stores.type_defs.intern((number, place));
            self.types.insert((name, self.str(&ty.name)), definition);
        }
        for (attr, place) in dialect.attrs.iter().zip(0..) {
            let definition = stores.attr_defs.intern((number, place));
            self.attrs.insert((name, self.str(&attr.name)), definition);
        }
    }
    /// Makes one kind of operation known here, by the name it has.
    pub fn know_op(&mut self, name: OpName) {
        self.ops.insert(self.stores.names.get(name.row()).text, name);
    }
    /// Makes one declared type known here, by the name it has. The number is what
    /// [`Context::type_number`] gives in the context that declared it.
    pub fn know_type(&mut self, definition: u32) {
        let stores = Arc::clone(&self.stores);
        let &(dialect, place) = stores.type_defs.get(definition);
        let dialect = stores.dialects.get(dialect);
        let name = (self.str(&dialect.name), self.str(&dialect.types[place as usize].name));
        self.types.insert(name, definition);
    }
    /// Makes one declared attribute known here, as [`Context::know_type`] does for a type.
    pub fn know_attr(&mut self, definition: u32) {
        let stores = Arc::clone(&self.stores);
        let &(dialect, place) = stores.attr_defs.get(definition);
        let dialect = stores.dialects.get(dialect);
        let name = (self.str(&dialect.name), self.str(&dialect.attrs[place as usize].name));
        self.attrs.insert(name, definition);
    }
    fn kind(&self, text: Str, declared: Option<Declared>) -> OpName {
        let kind = Kind { text, declared, defaults: OnceLock::new() };
        OpName::of(self.stores.names.intern(kind))
    }
    /// Reads the attributes that missing ones stand for. A text that can't be read is a mistake in a
    /// declaration, so the attribute then has no default.
    fn find_defaults(&self, number: u32) {
        let dialect = self.stores.dialects.get(number);
        for (def, place) in dialect.ops.iter().zip(0..) {
            let mut defaults: Vec<_> = Vec::new();
            for (name, attr) in &def.defaults {
                defaults.push((self.str(name), *attr, Fill::Default));
            }
            let slots = def.shape.iter().flat_map(|shape| &shape.attrs);
            defaults.extend(slots.filter_map(|slot| self.find_default(dialect, slot)));
            for (name, count) in def.shape.iter().flat_map(|shape| shape.segments()) {
                defaults.push((self.str(name), self.i32_array(&vec![0; count]), Fill::Default));
            }
            let kind = self.kind(self.str(&def.name), Some((number, place)));
            // A dialect is loaded once, so the place is still empty.
            let _ = self.stores.names.get(kind.row()).defaults.set(defaults.into());
        }
    }
    fn find_default(&self, dialect: &Dialect, slot: &AttrSlot) -> Option<(Str, Attr, Fill)> {
        let (value, fill) = match (&slot.default, &slot.constraint.property) {
            (Some(text), _) => {
                let fill = if slot.optional { Fill::Optional } else { Fill::Default };
                (crate::text::parse_attr(self, text).ok()?, fill)
            }
            (None, property) => (property.as_ref()?.zero(self, dialect), Fill::Zero),
        };
        Some((self.str(&slot.name), value, fill))
    }
    fn defaults(&self, op: OpName) -> &[(Str, Attr, Fill)] {
        self.stores.names.get(op.row()).defaults.get().map_or(&[], |all| all)
    }
    /// The attribute that a missing one stands for, if a format can leave it out.
    #[must_use]
    pub fn default_attr(&self, op: OpName, attr: &str) -> Option<Attr> {
        let mut defaults = self.defaults(op).iter().filter(|default| default.2 != Fill::Zero);
        defaults.find(|default| self.text(default.0) == attr).map(|default| default.1)
    }
    /// Adds the attributes that missing ones stand for, except where one can stay missing.
    pub fn add_defaults(
        &self,
        op: OpName,
        properties: &mut Vec<(Str, Attr)>,
        others: &mut Vec<(Str, Attr)>,
    ) {
        for &(name, value, fill) in self.defaults(op) {
            let attrs = if self.is_property(op, name) { &mut *properties } else { &mut *others };
            if fill != Fill::Optional && !attrs.iter().any(|attr| attr.0 == name) {
                attrs.push((name, value));
            }
        }
    }
    pub(crate) fn is_property(&self, op: OpName, name: Str) -> bool {
        let name = self.text(name);
        self.op_def(op).is_some_and(|def| def.properties.iter().any(|property| property == name))
    }
    /// Sorts attributes into the properties of an operation, among them what missing ones stand for,
    /// and all others.
    #[must_use]
    pub fn split_attrs(&self, op: OpName, given: Attr) -> (Option<Attr>, Attr) {
        if self.op_def(op).is_none() {
            return (None, given);
        }
        let (mut properties, mut others): (Vec<_>, _) =
            self.entries(given).iter().partition(|entry| self.is_property(op, entry.0));
        self.add_defaults(op, &mut properties, &mut others);
        let properties = Some(self.dict(properties)).filter(|&all| all != Attr::EMPTY);
        (properties, self.dict(others))
    }
    /// Says whether operations, types and attributes of unknown dialects are let in.
    #[must_use]
    pub fn with_unregistered(mut self, allow: bool) -> Self {
        self.allow_unregistered(allow);
        self
    }
    /// Says it for a context that is in use already.
    pub fn allow_unregistered(&mut self, allow: bool) {
        self.allow_unregistered = allow;
    }
    /// Says whether an error about an operation has a note that shows the operation, and how
    /// messages print operations.
    #[must_use]
    pub fn with_ops_in_errors(mut self, show: bool, options: PrintOptions) -> Self {
        self.show_ops = show;
        self.print_options = options;
        self
    }
    /// How messages print operations.
    #[must_use]
    pub fn print_options(&self) -> &PrintOptions {
        &self.print_options
    }
    pub(crate) fn shows_ops(&self) -> bool {
        self.show_ops
    }
    /// Whether operations, types and attributes of unknown dialects are let in.
    #[must_use]
    pub fn allows_unregistered(&self) -> bool {
        self.allow_unregistered
    }

    /// The dialects, `builtin` first.
    pub fn dialects(&self) -> impl Iterator<Item = &Dialect> {
        self.dialects.iter().map(|&number| self.stores.dialects.get(number))
    }
    /// The dialect with this name.
    #[must_use]
    pub fn dialect(&self, name: &str) -> Option<&Dialect> {
        let number = *self.dialect_names.get(&self.str(name))?;
        Some(self.stores.dialects.get(number))
    }
    /// The declaration of an operation, if it has one.
    #[must_use]
    pub fn op_def(&self, name: OpName) -> Option<&OpDef> {
        let (dialect, place) = self.stores.names.get(name.row()).declared?;
        Some(&self.stores.dialects.get(dialect).ops[place as usize])
    }
    /// The place of an operation in its dialect, if this type is the enum of the dialect's operations.
    #[must_use]
    pub fn place_in(&self, view: TypeId, name: OpName) -> Option<u32> {
        let (dialect, place) = self.stores.names.get(name.row()).declared?;
        (self.stores.dialects.get(dialect).view == Some(view)).then_some(place)
    }
    /// The dialect that declares an operation, or the one that its name begins with, if it is known.
    #[must_use]
    pub fn op_dialect(&self, name: OpName) -> Option<&Dialect> {
        match self.stores.names.get(name.row()).declared {
            Some((dialect, _)) => Some(self.stores.dialects.get(dialect)),
            None => self.dialect(self.op_name(name).split('.').next()?),
        }
    }
    /// The dialect and the declaration of one of its types.
    #[must_use]
    pub fn type_def(&self, definition: u32) -> (&Dialect, &ParamDef) {
        let &(dialect, place) = self.stores.type_defs.get(definition);
        let dialect = self.stores.dialects.get(dialect);
        (dialect, &dialect.types[place as usize])
    }
    /// The name that values of a type get when they have none, if the type's declaration gives one.
    #[must_use]
    pub fn value_name(&self, ty: Type) -> Option<&str> {
        let TypeData::Dialect { definition, .. } = self.type_data(ty) else { return None };
        self.type_def(*definition).1.value_name.as_deref()
    }
    /// The dialect and the declaration of one of its attributes.
    #[must_use]
    pub fn attr_def(&self, definition: u32) -> (&Dialect, &ParamDef) {
        let &(dialect, place) = self.stores.attr_defs.get(definition);
        let dialect = self.stores.dialects.get(dialect);
        (dialect, &dialect.attrs[place as usize])
    }
    /// The dialect and the declaration of one of its types or attributes.
    #[must_use]
    pub fn params_def(&self, definition: u32, is_type: bool) -> (&Dialect, &ParamDef) {
        if is_type { self.type_def(definition) } else { self.attr_def(definition) }
    }
    /// The number of a declared type, for [`TypeData::Dialect`].
    #[must_use]
    pub fn type_number(&self, dialect: &str, name: &str) -> Option<u32> {
        self.types.get(&(self.str(dialect), self.str(name))).copied()
    }
    /// The number of a declared attribute, for [`AttrData::Dialect`].
    #[must_use]
    pub fn attr_number(&self, dialect: &str, name: &str) -> Option<u32> {
        self.attrs.get(&(self.str(dialect), self.str(name))).copied()
    }

    /// Keeps a text.
    pub fn str(&self, text: &str) -> Str {
        Str::of(self.stores.texts.intern(text.into()))
    }
    /// A text that was kept.
    #[must_use]
    pub fn text(&self, text: Str) -> &str {
        self.stores.texts.get(text.row())
    }
    /// The kind of operation that this name stands for here.
    pub fn name(&self, name: &str) -> OpName {
        let text = self.str(name);
        self.ops.get(&text).copied().unwrap_or_else(|| self.kind(text, None))
    }
    /// The full name of an operation.
    #[must_use]
    pub fn op_name(&self, name: OpName) -> &str {
        self.text(self.stores.names.get(name.row()).text)
    }
    /// The kind of operation with this number.
    #[must_use]
    pub fn op_numbered(&self, number: u32) -> Option<OpName> {
        ((number as usize) < self.stores.names.len()).then(|| OpName::of(number))
    }
    /// Keeps a type. The caller has checked that it makes sense.
    pub fn ty(&self, data: TypeData) -> Type {
        Type::of(self.stores.types.intern(data))
    }
    /// What a type is.
    #[must_use]
    pub fn type_data(&self, ty: Type) -> &TypeData {
        self.stores.types.get(ty.row())
    }
    /// Keeps an attribute. The caller has checked that it makes sense.
    pub fn attr(&self, data: AttrData) -> Attr {
        Attr::of(self.stores.attrs.intern(data))
    }
    /// What an attribute is.
    #[must_use]
    pub fn attr_data(&self, attr: Attr) -> &AttrData {
        self.stores.attrs.get(attr.row())
    }

    /// Keeps a source text, and gives its number.
    pub fn add_source(&self, name: &str, text: &str) -> u32 {
        self.stores.sources.add(Source::new(name, Arc::from(text)))
    }
    /// A source text.
    #[must_use]
    pub fn source(&self, number: u32) -> &Source {
        self.stores.sources.get(number)
    }
    pub(crate) fn sources(&self) -> impl Iterator<Item = &Source> {
        (0..u32::try_from(self.stores.sources.len()).unwrap_or(0)).map(|row| self.source(row))
    }

    // What follows makes and reads the most common types and attributes.

    /// `iN`.
    pub fn int_type(&self, width: u32) -> Type {
        self.ty(TypeData::Integer { width, sign: Sign::None })
    }
    /// `f32` and the like.
    pub fn float_type(&self, kind: FloatKind) -> Type {
        self.ty(TypeData::Float(kind))
    }
    /// `(inputs) -> (results)`.
    pub fn function_type(&self, inputs: &[Type], results: &[Type]) -> Type {
        self.ty(TypeData::Function { inputs: inputs.into(), results: results.into() })
    }
    /// The number of bits of an integer or a float. An `index` counts as 64.
    #[must_use]
    pub fn width(&self, ty: Type) -> Option<u32> {
        match self.type_data(ty) {
            TypeData::Index => Some(64),
            TypeData::Integer { width, .. } => Some(*width),
            TypeData::Float(kind) => Some(kind.bits()),
            _ => None,
        }
    }
    /// The element type of a vector, tensor or memref.
    #[must_use]
    pub fn element_type(&self, ty: Type) -> Option<Type> {
        match self.type_data(ty) {
            TypeData::Vector { element, .. }
            | TypeData::Tensor { element, .. }
            | TypeData::UnrankedTensor { element }
            | TypeData::MemRef { element, .. }
            | TypeData::UnrankedMemRef { element, .. } => Some(*element),
            _ => None,
        }
    }
    /// The element type of a vector, tensor or memref, and any other type itself.
    #[must_use]
    pub fn scalar_type(&self, ty: Type) -> Type {
        self.element_type(ty).unwrap_or(ty)
    }
    /// The sizes of a vector, tensor or memref whose number of dimensions is known.
    #[must_use]
    pub fn shape(&self, ty: Type) -> Option<&[i64]> {
        match self.type_data(ty) {
            TypeData::Vector { shape, .. }
            | TypeData::Tensor { shape, .. }
            | TypeData::MemRef { shape, .. } => Some(shape),
            _ => None,
        }
    }
    /// The same shape with another element type. A type without elements becomes the new type.
    pub fn with_element(&self, ty: Type, element: Type) -> Type {
        let mut data = self.type_data(ty).clone();
        match &mut data {
            TypeData::Vector { element: old, .. }
            | TypeData::Tensor { element: old, .. }
            | TypeData::UnrankedTensor { element: old }
            | TypeData::MemRef { element: old, .. }
            | TypeData::UnrankedMemRef { element: old, .. } => *old = element,
            _ => return element,
        }
        self.ty(data)
    }

    /// `value : ty`, where the type is an integer's or `index`. The value is wrapped to fit.
    pub fn int(&self, ty: Type, value: i64) -> Attr {
        self.int_attr(ty, Int::new(self.width(ty).unwrap_or(64), value))
    }
    /// `value : ty`.
    pub fn int_attr(&self, ty: Type, value: Int) -> Attr {
        self.attr(AttrData::Integer { ty, value })
    }
    /// `value : ty` for a float.
    pub fn float_attr(&self, ty: Type, value: Float) -> Attr {
        self.attr(AttrData::Float { ty, bits: value.bits() })
    }
    /// `"text"`.
    pub fn string(&self, text: &str) -> Attr {
        self.attr(AttrData::String { text: self.str(text), ty: None })
    }
    /// `[a, b]`.
    pub fn array(&self, items: &[Attr]) -> Attr {
        self.attr(AttrData::Array(items.into()))
    }
    /// A type as an attribute.
    pub fn type_attr(&self, ty: Type) -> Attr {
        self.attr(AttrData::Type(ty))
    }
    /// `@name`.
    pub fn symbol(&self, name: &str) -> Attr {
        self.attr(AttrData::Symbol { root: self.str(name), nested: [].into() })
    }
    /// `affine_map<...>`.
    pub fn map_attr(&self, map: AffineMap) -> Attr {
        self.attr(AttrData::Map(map))
    }
    /// `{a = 1, b}` from any order. Of two entries with one name, the last one stays.
    pub fn dict(&self, mut entries: Vec<(Str, Attr)>) -> Attr {
        entries.sort_by(|a, b| self.text(a.0).cmp(self.text(b.0)));
        entries.reverse();
        entries.dedup_by_key(|entry| entry.0);
        entries.reverse();
        self.attr(AttrData::Dict(entries.into()))
    }
    /// `array<i64: ...>`.
    pub fn i64_array(&self, values: &[i64]) -> Attr {
        let bytes = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        self.attr(AttrData::DenseArray { element: Type::I64, count: values.len(), bytes })
    }
    /// `array<i32: ...>`.
    pub fn i32_array(&self, values: &[i32]) -> Attr {
        let bytes = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        self.attr(AttrData::DenseArray { element: Type::I32, count: values.len(), bytes })
    }
    /// The attribute of a dialect that holds one of a few named numbers.
    ///
    /// # Panics
    /// If the dialect or the attribute isn't declared.
    pub fn case_attr(&self, dialect: &str, name: &str, number: i64) -> Attr {
        let definition = self.attr_number(dialect, name).expect("a declared attribute");
        let params = [Some(self.int(Type::I64, number))].into();
        self.attr(AttrData::Dialect { definition, params })
    }
    /// A new `distinct` attribute, which equals no other.
    pub fn distinct(&self, value: Attr) -> Attr {
        let id = self.stores.distinct.fetch_add(1, Ordering::Relaxed);
        self.attr(AttrData::Distinct { id, value })
    }

    /// The entries of a dictionary, and none of anything else.
    #[must_use]
    pub fn entries(&self, dict: Attr) -> &[(Str, Attr)] {
        if let AttrData::Dict(entries) = self.attr_data(dict) { entries } else { &[] }
    }
    /// The entry of a dictionary with this name.
    #[must_use]
    pub fn entry(&self, dict: Attr, name: &str) -> Option<Attr> {
        self.entries(dict).iter().find(|(key, _)| self.text(*key) == name).map(|entry| entry.1)
    }
    /// The text of a string attribute.
    #[must_use]
    pub fn as_str(&self, attr: Attr) -> Option<&str> {
        if let AttrData::String { text, .. } = self.attr_data(attr) {
            Some(self.text(*text))
        } else {
            None
        }
    }
    /// The number in an integer attribute.
    #[must_use]
    pub fn as_int(&self, attr: Attr) -> Option<&Int> {
        if let AttrData::Integer { value, .. } = self.attr_data(attr) { Some(value) } else { None }
    }
    /// The number in an integer attribute, if it fits.
    #[must_use]
    pub fn as_i64(&self, attr: Attr) -> Option<i64> {
        self.as_int(attr).and_then(Int::as_i64)
    }
    /// The number in a float attribute.
    #[must_use]
    pub fn as_float(&self, attr: Attr) -> Option<Float> {
        let AttrData::Float { ty, bits } = self.attr_data(attr) else { return None };
        let TypeData::Float(kind) = self.type_data(*ty) else { return None };
        Some(Float::from_bits(*kind, *bits))
    }
    /// The type in a type attribute.
    #[must_use]
    pub fn as_type(&self, attr: Attr) -> Option<Type> {
        if let AttrData::Type(ty) = self.attr_data(attr) { Some(*ty) } else { None }
    }
    /// The items of an array attribute.
    #[must_use]
    pub fn as_array(&self, attr: Attr) -> Option<&[Attr]> {
        if let AttrData::Array(items) = self.attr_data(attr) { Some(items) } else { None }
    }
    /// The numbers of an `array<iN: ...>` attribute, if each fits.
    #[must_use]
    pub fn as_ints(&self, attr: Attr) -> Option<Vec<i64>> {
        let AttrData::DenseArray { element, count, bytes } = self.attr_data(attr) else {
            return None;
        };
        let TypeData::Integer { width, .. } = self.type_data(*element) else { return None };
        let size = width.div_ceil(8) as usize;
        if size == 0 {
            return Some(vec![0; *count]);
        }
        // An i1 is kept in a byte, and is 1 when true.
        let one = |chunk: &[u8]| {
            let value = Int::from_bytes(*width, chunk);
            if *width == 1 { value.as_u64()?.try_into().ok() } else { value.as_i64() }
        };
        bytes.chunks(size).map(one).collect()
    }
    /// The numbers of an `array<f32: ...>` or another array of floats.
    #[must_use]
    pub fn as_floats(&self, attr: Attr) -> Option<Vec<f64>> {
        let AttrData::DenseArray { element, bytes, .. } = self.attr_data(attr) else { return None };
        let TypeData::Float(kind) = self.type_data(*element) else { return None };
        let one = |chunk: &[u8]| {
            Float::from_bits(*kind, Int::from_bytes(kind.bits(), chunk).low_u128()).to_f64()
        };
        Some(bytes.chunks(kind.bits().div_ceil(8) as usize).map(one).collect())
    }
    /// How many numbers an `array<i32: ...>` attribute has.
    pub(crate) fn i32_count(&self, attr: Attr) -> Option<usize> {
        match self.attr_data(attr) {
            AttrData::DenseArray { element: Type::I32, count, .. } => Some(*count),
            _ => None,
        }
    }
    /// The first and the further names of a symbol reference.
    #[must_use]
    pub fn as_symbol(&self, attr: Attr) -> Option<(Str, &[Str])> {
        match self.attr_data(attr) {
            AttrData::Symbol { root, nested } => Some((*root, nested)),
            _ => None,
        }
    }
    /// The location that an attribute is.
    #[must_use]
    pub fn location(&self, attr: Attr) -> Option<&Location> {
        if let AttrData::Location(location) = self.attr_data(attr) { Some(location) } else { None }
    }
    /// The type that an attribute's value has, for the attributes that have one.
    #[must_use]
    pub fn attr_type(&self, attr: Attr) -> Option<Type> {
        match self.attr_data(attr) {
            AttrData::Integer { ty, .. }
            | AttrData::Float { ty, .. }
            | AttrData::Dense { ty, .. }
            | AttrData::DenseStrings { ty, .. }
            | AttrData::Sparse { ty, .. }
            | AttrData::Resource { ty, .. }
            | AttrData::Opaque { ty, .. } => Some(*ty),
            AttrData::String { ty, .. } => Some(ty.unwrap_or(Type::NONE)),
            AttrData::Dialect { definition, params } => {
                let typed = self.attr_def(*definition).1.typed_by?;
                params.get(typed).copied().flatten().and_then(|param| self.as_type(param))
            }
            _ => None,
        }
    }
    /// A whole number of any size as an attribute, wrapped to the type's width.
    pub fn big_int(&self, ty: Type, value: &BigInt) -> Attr {
        self.int_attr(ty, Int::from_big(self.width(ty).unwrap_or(64), value))
    }
    /// How many types and attributes are kept.
    #[must_use]
    pub fn kept(&self) -> (usize, usize) {
        (self.stores.types.len(), self.stores.attrs.len())
    }
}

/// A hash that is the same on every run.
#[must_use]
pub fn stable_hash(value: &impl std::hash::Hash) -> u64 {
    BuildHasherDefault::<rustc_hash::FxHasher>::default().hash_one(value)
}
