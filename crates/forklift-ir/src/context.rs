//! The context: the dialects in use, and everything that is kept once.

use std::hash::{BuildHasher, BuildHasherDefault};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use num_bigint::BigInt;
use rustc_hash::FxHashMap;

use crate::affine::AffineMap;
use crate::data::{Attr, AttrData, Location, OpName, Sign, Stores, Str, Type, TypeData};
use crate::dialect::{Dialect, OpDef, ParamDef};
use crate::float::{Float, FloatKind};
use crate::int::Int;
use crate::location::Source;
use crate::text::PrintOptions;

/// The dialects in use, and the types, attributes, names and sources that modules share.
///
/// The dialects are given once, when the context is made. All else is added through `&self`, from any
/// number of threads. Its parts are only ever added, so memory is given back when the context goes.
pub struct Context {
    stores: Stores,
    dialects: Vec<Dialect>,
    /// Where each operation's declaration is: the dialect, and the place in it.
    ops: Vec<(u32, u32)>,
    types: Vec<(u32, u32)>,
    attrs: Vec<(u32, u32)>,
    dialect_names: FxHashMap<Box<str>, u32>,
    /// Whether operations, types and attributes of unknown dialects are let in.
    allow_unregistered: bool,
    /// Whether errors about an operation show it.
    show_ops: bool,
    /// How errors show an operation.
    print_options: PrintOptions,
    distinct: AtomicU64,
    /// What missing attributes of each operation stand for, and whether they can stay missing.
    defaults: FxHashMap<OpName, Vec<(Str, Attr, bool)>>,
}

impl Context {
    /// A context with these dialects, and `builtin`.
    #[must_use]
    pub fn new(mut dialects: Vec<Dialect>) -> Self {
        dialects.insert(0, crate::builtin::dialect());
        let mut cx = Self {
            stores: Stores::default(),
            dialects: Vec::new(),
            ops: Vec::new(),
            types: Vec::new(),
            attrs: Vec::new(),
            dialect_names: FxHashMap::default(),
            allow_unregistered: false,
            show_ops: false,
            print_options: PrintOptions::default(),
            distinct: AtomicU64::new(0),
            defaults: FxHashMap::default(),
        };
        for data in Type::fixed() {
            cx.ty(data);
        }
        for data in Attr::fixed() {
            cx.attr(data);
        }
        for (at, dialect) in (0..).zip(&dialects) {
            cx.dialect_names.insert(dialect.name.clone().into(), at);
            for (op, place) in dialect.ops.iter().zip(0..) {
                let name = cx.str(&op.name);
                cx.stores.names.intern(name);
                cx.ops.push((at, place));
            }
            cx.types.extend((0..).take(dialect.types.len()).map(|place| (at, place)));
            cx.attrs.extend((0..).take(dialect.attrs.len()).map(|place| (at, place)));
        }
        cx.dialects = dialects;
        cx.find_defaults();
        cx
    }
    /// Reads the attributes that missing ones stand for. A text that can't be read is a mistake in a
    /// declaration, so the attribute then has no default.
    fn find_defaults(&mut self) {
        let mut all = FxHashMap::default();
        for def in self.dialects.iter().flat_map(|dialect| &dialect.ops) {
            let Some(shape) = &def.shape else { continue };
            let read = |slot: &crate::declare::AttrSlot| {
                let value = crate::text::parse_attr(self, slot.default.as_deref()?).ok()?;
                Some((self.str(&slot.name), value, slot.optional))
            };
            let mut defaults: Vec<_> = shape.attrs.iter().filter_map(read).collect();
            for (name, count) in shape.segments() {
                defaults.push((self.str(name), self.i32_array(&vec![0; count]), false));
            }
            if !defaults.is_empty() {
                all.insert(self.name(&def.name), defaults);
            }
        }
        self.defaults = all;
    }
    /// The attribute that a missing one stands for.
    #[must_use]
    pub fn default_attr(&self, op: OpName, attr: &str) -> Option<Attr> {
        let mut defaults = self.defaults.get(&op)?.iter();
        defaults.find(|default| self.text(default.0) == attr).map(|default| default.1)
    }
    /// Adds the attributes that missing ones stand for, except where one can stay missing.
    pub fn add_defaults(&self, op: OpName, attrs: &mut Vec<(Str, Attr)>) {
        for &(name, value, optional) in self.defaults.get(&op).into_iter().flatten() {
            if !optional && !attrs.iter().any(|attr| attr.0 == name) {
                attrs.push((name, value));
            }
        }
    }
    /// Sorts attributes into the properties of an operation, among them what missing ones stand for,
    /// and all others.
    #[must_use]
    pub fn split_attrs(&self, op: OpName, given: Attr) -> (Option<Attr>, Attr) {
        let Some(def) = self.op_def(op) else { return (None, given) };
        let is_property =
            |&(name, _): &(Str, Attr)| def.properties.iter().any(|p| p == self.text(name));
        let (mut properties, others): (Vec<_>, _) =
            self.entries(given).iter().partition(|entry| is_property(entry));
        self.add_defaults(op, &mut properties);
        let properties = Some(self.dict(properties)).filter(|&all| all != Attr::EMPTY);
        (properties, self.dict(others))
    }
    /// Says whether operations, types and attributes of unknown dialects are let in.
    #[must_use]
    pub fn with_unregistered(mut self, allow: bool) -> Self {
        self.allow_unregistered = allow;
        self
    }
    /// Says whether an error about an operation has a note that shows the operation, and how
    /// messages print operations.
    #[must_use]
    pub fn with_ops_in_errors(mut self, show: bool, options: PrintOptions) -> Self {
        self.show_ops = show;
        self.print_options = options;
        self
    }
    pub(crate) fn print_options(&self) -> &PrintOptions {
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
    #[must_use]
    pub fn dialects(&self) -> &[Dialect] {
        &self.dialects
    }
    /// The dialect with this name.
    #[must_use]
    pub fn dialect(&self, name: &str) -> Option<&Dialect> {
        self.dialect_names.get(name).map(|&at| &self.dialects[at as usize])
    }
    /// The declaration of an operation, if its dialect is known and has it.
    #[must_use]
    pub fn op_def(&self, name: OpName) -> Option<&OpDef> {
        let &(dialect, place) = self.ops.get(name.row() as usize)?;
        Some(&self.dialects[dialect as usize].ops[place as usize])
    }
    /// The dialect that an operation's name begins with, if it is known.
    #[must_use]
    pub fn op_dialect(&self, name: OpName) -> Option<&Dialect> {
        match self.ops.get(name.row() as usize) {
            Some(&(dialect, _)) => Some(&self.dialects[dialect as usize]),
            None => self.dialect(self.op_name(name).split('.').next()?),
        }
    }
    /// The dialect and the declaration of one of its types.
    #[must_use]
    pub fn type_def(&self, definition: u32) -> (&Dialect, &ParamDef) {
        let (dialect, place) = self.types[definition as usize];
        let dialect = &self.dialects[dialect as usize];
        (dialect, &dialect.types[place as usize])
    }
    /// The dialect and the declaration of one of its attributes.
    #[must_use]
    pub fn attr_def(&self, definition: u32) -> (&Dialect, &ParamDef) {
        let (dialect, place) = self.attrs[definition as usize];
        let dialect = &self.dialects[dialect as usize];
        (dialect, &dialect.attrs[place as usize])
    }
    /// The number of a declared type, for [`TypeData::Dialect`].
    #[must_use]
    pub fn type_number(&self, dialect: &str, name: &str) -> Option<u32> {
        self.number(&self.types, |d| &d.types, dialect, name)
    }
    /// The number of a declared attribute, for [`AttrData::Dialect`].
    #[must_use]
    pub fn attr_number(&self, dialect: &str, name: &str) -> Option<u32> {
        self.number(&self.attrs, |d| &d.attrs, dialect, name)
    }
    fn number(
        &self,
        all: &[(u32, u32)],
        defs: fn(&Dialect) -> &Vec<ParamDef>,
        dialect: &str,
        name: &str,
    ) -> Option<u32> {
        let at = *self.dialect_names.get(dialect)?;
        let place = defs(&self.dialects[at as usize]).iter().position(|def| def.name == name)?;
        let first = all.iter().position(|&(owner, _)| owner == at)?;
        u32::try_from(first + place).ok()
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
    /// The number of an operation's name.
    pub fn name(&self, name: &str) -> OpName {
        OpName::of(self.stores.names.intern(self.str(name)))
    }
    /// The full name of an operation.
    #[must_use]
    pub fn op_name(&self, name: OpName) -> &str {
        self.text(*self.stores.names.get(name.row()))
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
    /// A new `distinct` attribute, which equals no other.
    pub fn distinct(&self, value: Attr) -> Attr {
        let id = self.distinct.fetch_add(1, Ordering::Relaxed);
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
