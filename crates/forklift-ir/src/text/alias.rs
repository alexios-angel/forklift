//! Short names for long attributes and types: `#map = affine_map<...>`.
//!
//! Which ones get a name, and in what order they are listed, follows `AliasInitializer` in
//! `mlir/lib/IR/AsmPrinter.cpp` of LLVM 23.1.4.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::context::Context;
use crate::data::{Attr, AttrData, Location, Type, TypeData};
use crate::declare::Subject;

/// What can have a short name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    Attr(Attr),
    Type(Type),
}

/// A short name.
pub(super) struct Alias {
    pub(super) item: Item,
    pub(super) name: String,
    /// Whether it can be listed after the module, as locations are.
    pub(super) deferred: bool,
}

/// The short names, in the order in which they are listed.
#[derive(Default)]
pub(super) struct Aliases {
    pub(super) list: Vec<Alias>,
    places: FxHashMap<Item, usize>,
}

impl Aliases {
    pub(super) fn get(&self, item: Item) -> Option<&Alias> {
        self.places.get(&item).map(|&at| &self.list[at])
    }
}

struct Seen {
    item: Item,
    name: Option<String>,
    depth: usize,
    deferred: bool,
    children: Vec<usize>,
}

/// What is inside the item that is being looked at.
struct Frame {
    children: Vec<usize>,
    depth: usize,
    deferred: bool,
}

/// Finds everything that a module's text will name.
#[derive(Default)]
pub(super) struct Collector {
    seen: Vec<Seen>,
    places: FxHashMap<Item, usize>,
    frames: Vec<Frame>,
}

impl Collector {
    /// Whether the frames of a visit are open: what is met now is inside another item.
    fn deferred(&self) -> bool {
        self.frames.last().is_some_and(|frame| frame.deferred)
    }
    /// Notes an item that the text shows. Gives false if it was known, or else opens a frame for
    /// what is inside it, which [`Collector::close`] ends.
    pub(super) fn open(&mut self, cx: &Context, item: Item, deferred: bool) -> bool {
        let deferred = deferred || self.deferred();
        if let Some(&at) = self.places.get(&item) {
            if !deferred {
                self.show_first(at);
            }
            self.record(at);
            return false;
        }
        let name = natural_name(cx, item);
        let depth = usize::from(name.is_some());
        self.places.insert(item, self.seen.len());
        self.seen.push(Seen { item, name, depth, deferred, children: Vec::new() });
        self.frames.push(Frame { children: Vec::new(), depth: 0, deferred });
        true
    }
    pub(super) fn close(&mut self, item: Item) {
        let frame = self.frames.pop().expect("a frame that open() made");
        let at = self.places[&item];
        self.seen[at].children = frame.children;
        if frame.depth > 0 {
            self.seen[at].depth = frame.depth + 1;
        }
        self.record(at);
    }
    fn record(&mut self, at: usize) {
        let depth = self.seen[at].depth;
        if let Some(frame) = self.frames.last_mut() {
            frame.children.push(at);
            frame.depth = frame.depth.max(depth);
        }
    }
    /// Has an item, and all in it, listed before the module.
    fn show_first(&mut self, at: usize) {
        if std::mem::replace(&mut self.seen[at].deferred, false) {
            for child in self.seen[at].children.clone() {
                self.show_first(child);
            }
        }
    }
    /// Gives each item its final name.
    pub(super) fn finish(mut self) -> Aliases {
        self.seen.retain(|seen| seen.name.is_some());
        // What is inside something else comes before it.
        self.seen.sort_by(|a, b| {
            let is_attr = |seen: &Seen| matches!(seen.item, Item::Attr(_));
            (a.depth, is_attr(a), &a.name).cmp(&(b.depth, is_attr(b), &b.name))
        });
        let mut used = FxHashSet::default();
        let mut counts = FxHashMap::<String, u32>::default();
        let mut aliases = Aliases::default();
        for seen in self.seen {
            let name = unique(seen.name.unwrap_or_default(), &mut used, &mut counts);
            aliases.places.insert(seen.item, aliases.list.len());
            aliases.list.push(Alias { item: seen.item, name, deferred: seen.deferred });
        }
        aliases
    }
}

fn unique(
    name: String,
    used: &mut FxHashSet<String>,
    counts: &mut FxHashMap<String, u32>,
) -> String {
    if used.insert(name.clone()) {
        return name;
    }
    let mut stem = name;
    if stem.ends_with(|c: char| c.is_ascii_digit()) {
        stem.push('_');
    }
    let count = counts.entry(stem.clone()).or_insert(1);
    loop {
        let name = format!("{stem}{count}");
        *count += 1;
        if used.insert(name.clone()) {
            return name;
        }
    }
}

/// The name that an item would like to have, if it is of a kind that gets one. What a dialect says
/// comes before the usual names.
fn natural_name(cx: &Context, item: Item) -> Option<String> {
    let subject = match item {
        Item::Attr(attr) => Subject::Attr(attr),
        Item::Type(ty) => Subject::Type(ty),
    };
    let given = cx.dialects().find_map(|dialect| dialect.short_name?(cx, subject));
    let name = given.or_else(|| usual_name(cx, item))?;
    Some(super::sanitized(&name, "$_-"))
}

fn usual_name(cx: &Context, item: Item) -> Option<String> {
    let name = match item {
        Item::Type(ty) => match cx.type_data(ty) {
            TypeData::Tuple(items) if items.len() > 16 => "tuple",
            TypeData::Dialect { definition, .. } => {
                let def = cx.type_def(*definition).1;
                return def.alias.then(|| def.name.clone());
            }
            _ => return None,
        },
        Item::Attr(attr) => match cx.attr_data(attr) {
            AttrData::Map(_) => "map",
            AttrData::Set(_) => "set",
            AttrData::Location(_) => "loc",
            AttrData::Distinct { value, .. } if *value != Attr::UNIT => "distinct",
            AttrData::Dialect { definition, .. } => {
                let def = cx.attr_def(*definition).1;
                return def.alias.then(|| def.name.clone());
            }
            _ => return None,
        },
    };
    Some(name.to_owned())
}

/// The attributes and types that are written inside a builtin attribute, in order. The type of a
/// number isn't among them, because MLIR doesn't look there.
pub(crate) fn inside_attr(cx: &Context, attr: Attr, elide_type: bool) -> Vec<Item> {
    let mut inside = Vec::new();
    match cx.attr_data(attr) {
        AttrData::Integer { .. } | AttrData::Float { .. } => return inside,
        AttrData::Distinct { value, .. } => inside.push(Item::Attr(*value)),
        AttrData::Dict(entries) => inside.extend(entries.iter().map(|entry| Item::Attr(entry.1))),
        AttrData::Array(items) => inside.extend(items.iter().map(|&item| Item::Attr(item))),
        AttrData::Type(ty) => inside.push(Item::Type(*ty)),
        AttrData::Location(location) => {
            inside.extend(inside_location(location).into_iter().map(Item::Attr));
        }
        _ => {}
    }
    if !elide_type && let Some(ty) = cx.attr_type(attr).filter(|&ty| ty != Type::NONE) {
        inside.push(Item::Type(ty));
    }
    inside
}

fn inside_location(location: &Location) -> Vec<Attr> {
    match location {
        Location::Name { child, .. } if *child != Attr::UNKNOWN => vec![*child],
        Location::CallSite { callee, caller } => vec![*callee, *caller],
        Location::Fused { parts, metadata } => metadata.iter().chain(parts).copied().collect(),
        _ => Vec::new(),
    }
}

/// The attributes and types that are written inside a builtin type, in order.
pub(crate) fn inside_type(cx: &Context, ty: Type) -> Vec<Item> {
    let types = |types: &[Type]| types.iter().map(|&ty| Item::Type(ty)).collect::<Vec<_>>();
    match cx.type_data(ty) {
        TypeData::Function { inputs, results } => [types(inputs), types(results)].concat(),
        TypeData::Tuple(items) => types(items),
        TypeData::Complex(element)
        | TypeData::Vector { element, .. }
        | TypeData::UnrankedTensor { element } => types(&[*element]),
        TypeData::Tensor { element, encoding: more, .. }
        | TypeData::UnrankedMemRef { element, space: more } => {
            let more = more.map(Item::Attr);
            std::iter::once(Item::Type(*element)).chain(more).collect()
        }
        TypeData::MemRef { element, layout, space, .. } => {
            let layout = (!is_identity(cx, *layout)).then_some(Item::Attr(*layout));
            let space = space.map(Item::Attr);
            std::iter::once(Item::Type(*element)).chain(layout).chain(space).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether a memref's layout is the plain one, which isn't written.
pub(super) fn is_identity(cx: &Context, layout: Attr) -> bool {
    matches!(cx.attr_data(layout), AttrData::Map(map) if map.is_identity())
}
