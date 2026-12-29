//! Changing attributes and types that are inside others.

use rustc_hash::FxHashMap;

use crate::context::Context;
use crate::data::{Attr, AttrData, Location, Params, Type, TypeData};

/// Puts other attributes or types in place of some, wherever they are inside another one.
///
/// Attributes and types never change. So a new one is made of each that has a changed one inside.
pub struct Replacer<'a> {
    cx: &'a Context,
    /// What to put in place of an attribute. `None` to look inside it.
    change: &'a dyn Fn(Item) -> Option<Item>,
    /// What came of those seen before.
    done: FxHashMap<Item, Item>,
}

/// An attribute or a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    /// An attribute.
    Attr(Attr),
    /// A type.
    Type(Type),
}

impl<'a> Replacer<'a> {
    /// `change` gives what to put in place of an attribute or type, which has to be of the same
    /// sort. With `None` it stays, and what is inside it is looked at.
    pub fn new(cx: &'a Context, change: &'a dyn Fn(Item) -> Option<Item>) -> Self {
        Self { cx, change, done: FxHashMap::default() }
    }
    /// The attribute with all replaced.
    pub fn attr(&mut self, attr: Attr) -> Attr {
        match self.item(Item::Attr(attr)) {
            Item::Attr(attr) => attr,
            Item::Type(ty) => self.cx.type_attr(ty),
        }
    }
    /// The type with all replaced.
    pub fn ty(&mut self, ty: Type) -> Type {
        match self.item(Item::Type(ty)) {
            Item::Type(new) => new,
            Item::Attr(_) => ty,
        }
    }
    fn item(&mut self, item: Item) -> Item {
        if let Some(&known) = self.done.get(&item) {
            return known;
        }
        let new = (self.change)(item).unwrap_or_else(|| match item {
            Item::Attr(attr) => Item::Attr(self.inside_attr(attr)),
            Item::Type(ty) => Item::Type(self.inside_type(ty)),
        });
        self.done.insert(item, new);
        new
    }
    fn attrs(&mut self, all: &[Attr]) -> Box<[Attr]> {
        all.iter().map(|&attr| self.attr(attr)).collect()
    }
    fn types(&mut self, all: &[Type]) -> Box<[Type]> {
        all.iter().map(|&ty| self.ty(ty)).collect()
    }
    fn params(&mut self, all: &Params) -> Params {
        all.iter().map(|param| param.map(|attr| self.attr(attr))).collect()
    }
    fn inside_attr(&mut self, attr: Attr) -> Attr {
        let mut data = self.cx.attr_data(attr).clone();
        match &mut data {
            AttrData::Array(items) => *items = self.attrs(items),
            AttrData::Dict(entries) => entries.iter_mut().for_each(|(_, it)| *it = self.attr(*it)),
            AttrData::Distinct { value, .. } => *value = self.attr(*value),
            AttrData::Location(location) => self.location(location),
            AttrData::Dialect { params, .. } => *params = self.params(params),
            AttrData::Type(ty)
            | AttrData::Integer { ty, .. }
            | AttrData::Float { ty, .. }
            | AttrData::String { ty: Some(ty), .. }
            | AttrData::Dense { ty, .. }
            | AttrData::DenseStrings { ty, .. }
            | AttrData::Resource { ty, .. }
            | AttrData::Opaque { ty, .. } => *ty = self.ty(*ty),
            AttrData::Sparse { ty, indices, values } => {
                (*ty, *indices, *values) = (self.ty(*ty), self.attr(*indices), self.attr(*values));
            }
            AttrData::Unit
            | AttrData::String { ty: None, .. }
            | AttrData::Symbol { .. }
            | AttrData::Map(_)
            | AttrData::Set(_)
            | AttrData::DenseArray { .. }
            | AttrData::Strided { .. } => return attr,
        }
        self.cx.attr(data)
    }
    fn location(&mut self, location: &mut Location) {
        match location {
            Location::Unknown | Location::File { .. } => {}
            Location::Name { child, .. } => *child = self.attr(*child),
            Location::CallSite { callee, caller } => {
                (*callee, *caller) = (self.attr(*callee), self.attr(*caller));
            }
            Location::Fused { parts, metadata } => {
                *parts = self.attrs(parts);
                *metadata = metadata.map(|attr| self.attr(attr));
            }
        }
    }
    fn inside_type(&mut self, ty: Type) -> Type {
        let mut data = self.cx.type_data(ty).clone();
        match &mut data {
            TypeData::Complex(element)
            | TypeData::Vector { element, .. }
            | TypeData::UnrankedTensor { element } => *element = self.ty(*element),
            TypeData::Function { inputs, results } => {
                (*inputs, *results) = (self.types(inputs), self.types(results));
            }
            TypeData::Tuple(items) => *items = self.types(items),
            TypeData::Tensor { element, encoding: more, .. }
            | TypeData::UnrankedMemRef { element, space: more } => {
                (*element, *more) = (self.ty(*element), more.map(|attr| self.attr(attr)));
            }
            TypeData::MemRef { element, layout, space, .. } => {
                (*element, *layout) = (self.ty(*element), self.attr(*layout));
                *space = space.map(|attr| self.attr(attr));
            }
            TypeData::Dialect { params, .. } => *params = self.params(params),
            TypeData::Index
            | TypeData::None
            | TypeData::Token
            | TypeData::Integer { .. }
            | TypeData::Float(_)
            | TypeData::Opaque { .. } => return ty,
        }
        self.cx.ty(data)
    }
}
