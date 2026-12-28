//! The names that values and blocks have in the text.
//!
//! This follows `SSANameState` in `mlir/lib/IR/AsmPrinter.cpp` of LLVM 23.1.4, so that a module has
//! the same names in both.

use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use super::print::PrintOptions;
use super::sanitized;
use crate::body::{BlockId, Body, OpId, OpRef, RegionId, Source, ValueId};
use crate::context::Context;
use crate::data::{Attr, Location};
use crate::ids::Id as _;

/// A value's name, without the `%`.
#[derive(Clone)]
pub(super) enum ValueName {
    Number(u32),
    Text(Box<str>),
}

/// The names in one body.
#[derive(Default)]
struct BodyNames {
    values: Vec<Option<ValueName>>,
    /// The number of each block in its region.
    blocks: Vec<u32>,
    /// Numbers for operations without results, which comments about users need.
    ops: FxHashMap<OpId, u32>,
}

/// The names in a module.
#[derive(Default)]
pub(super) struct Names {
    bodies: FxHashMap<*const Body, BodyNames>,
}

#[derive(Clone, Copy, Default)]
struct Counters {
    value: u32,
    argument: u32,
    conflict: u32,
}

/// Goes through a module and gives the names.
struct Namer<'a> {
    cx: &'a Context,
    options: &'a PrintOptions,
    names: Names,
    next: Counters,
    used: FxHashSet<Box<str>>,
    /// The names of the regions that are open, so that those of a finished one can go.
    log: Vec<Box<str>>,
}

impl Names {
    pub(super) fn new(cx: &Context, options: &PrintOptions, op: OpRef<'_>) -> Self {
        let mut namer = Namer {
            cx,
            options,
            names: Self::default(),
            next: Counters::default(),
            used: FxHashSet::default(),
            log: Vec::new(),
        };
        namer.add_body(op.body);
        let mut open = Vec::new();
        namer.open_regions(op, &mut open);
        namer.name_op(op.body, op.id);
        while let Some(region) = open.pop() {
            namer.visit(&region, &mut open);
        }
        namer.names
    }
    fn body(&self, body: &Body) -> Option<&BodyNames> {
        self.bodies.get(&std::ptr::from_ref(body))
    }
    /// The name of a value or, if it is one of several results, of the first of them.
    pub(super) fn value(&self, body: &Body, value: ValueId) -> Option<&ValueName> {
        self.body(body)?.values.get(value.row())?.as_ref()
    }
    /// The result that carries the name, and the number of this one after it.
    pub(super) fn head(&self, body: &Body, value: ValueId) -> (ValueId, Option<usize>) {
        let Source::Op(op) = body.source(value) else { return (value, None) };
        let (number, count) = (body.index(value), body.result_count(op));
        let is_named = |at: &usize| self.value(body, body.result(op, *at)).is_some();
        let start = (0..=number).rev().find(is_named).unwrap_or(0);
        let end = (number + 1..count).find(is_named).unwrap_or(count);
        (body.result(op, start), (end - start > 1).then_some(number - start))
    }
    /// The results that carry names, and how many results each name stands for.
    pub(super) fn groups(&self, body: &Body, op: OpId) -> SmallVec<[(ValueId, usize); 1]> {
        let mut groups = SmallVec::<[(ValueId, usize); 1]>::new();
        for value in body.results(op) {
            match groups.last_mut() {
                Some(group) if self.value(body, value).is_none() => group.1 += 1,
                _ => groups.push((value, 1)),
            }
        }
        groups
    }
    pub(super) fn block(&self, body: &Body, block: BlockId) -> Option<u32> {
        self.body(body)?.blocks.get(block.row()).copied()
    }
    pub(super) fn op(&self, body: &Body, op: OpId) -> Option<u32> {
        self.body(body)?.ops.get(&op).copied()
    }
}

/// A region whose values are still to be named, and how things stood where it is.
struct OpenRegion<'a> {
    body: &'a Body,
    region: RegionId,
    next: Counters,
    scope: usize,
}

impl Namer<'_> {
    fn open_regions<'a>(&self, op: OpRef<'a>, open: &mut Vec<OpenRegion<'a>>) {
        let (body, next, scope) = (op.body, self.next, self.log.len());
        open.extend(op.regions().iter().map(|&region| OpenRegion { body, region, next, scope }));
    }
    fn visit<'a>(&mut self, at: &OpenRegion<'a>, open: &mut Vec<OpenRegion<'a>>) {
        if !self.options.unique_ids && !self.options.generic {
            self.next = at.next;
        }
        for name in self.log.drain(at.scope..) {
            self.used.remove(&name);
        }
        let body = at.body;
        self.name_region(body, at.region);
        for op in body.region_blocks(at.region).flat_map(|block| body.block_ops(block)) {
            let inner = body.op(op);
            if !std::ptr::eq(inner.body, body) {
                self.add_body(inner.body);
            }
            self.open_regions(inner, open);
        }
    }
    fn add_body(&mut self, body: &Body) {
        let (values, blocks) = body.table_sizes();
        let names =
            BodyNames { values: vec![None; values], blocks: vec![0; blocks], ..Default::default() };
        self.names.bodies.insert(body, names);
    }
    fn names(&mut self, body: &Body) -> &mut BodyNames {
        self.names.bodies.get_mut(&std::ptr::from_ref(body)).expect("a body that was added")
    }
    fn name_region(&mut self, body: &Body, region: RegionId) {
        for (block, number) in body.region_blocks(region).zip(0..) {
            self.names(body).blocks[block.row()] = number;
            for index in 0..body.args(block).len() {
                self.name_arg(body, block, index, number == 0);
            }
            body.block_ops(block).for_each(|op| self.name_op(body, op));
        }
    }
    fn name_arg(&mut self, body: &Body, block: BlockId, index: usize, in_entry: bool) {
        let mut name = None;
        if in_entry {
            name = Some(format!("arg{}", self.next.argument));
            self.next.argument += 1;
        }
        let value = body.args(block)[index];
        let from_loc = self.name_in_loc(body.arg_loc(block, index).to_attr(self.cx));
        self.set(body, value, self.kept(body, value).or(from_loc).or(name));
    }
    fn name_op(&mut self, body: &Body, op: OpId) {
        if body.result_count(op) == 0 {
            if self.options.value_users {
                let number = self.next.value;
                self.names(body).ops.insert(op, number);
                self.next.value += 1;
            }
            return;
        }
        if self.kept_names(body, op) {
            return;
        }
        let from_loc = self.name_in_loc(body.loc(op).to_attr(self.cx));
        for (value, name) in self.own_names(body.op(op)) {
            self.set(body, value, from_loc.clone().or(Some(name)));
        }
        let first = body.result(op, 0);
        if self.names(body).values[first.row()].is_none() {
            self.set(body, first, from_loc);
        }
    }
    /// The name that a value was given in this body.
    fn kept(&self, body: &Body, value: ValueId) -> Option<String> {
        body.value_name(value).map(|name| self.cx.text(name).to_owned())
    }
    /// Uses the names that the results were given in this body, if there are any. A result without
    /// one goes with those before it.
    fn kept_names(&mut self, body: &Body, op: OpId) -> bool {
        let kept: SmallVec<[_; 1]> = body.results(op).map(|value| self.kept(body, value)).collect();
        if kept.iter().all(Option::is_none) {
            return false;
        }
        for ((value, name), number) in body.results(op).zip(kept).zip(0..) {
            if name.is_some() || number == 0 {
                self.set(body, value, name);
            }
        }
        true
    }
    /// The names that an operation gives to its results.
    fn own_names(&self, op: OpRef<'_>) -> Vec<(ValueId, String)> {
        let mut given = Vec::new();
        let names = op.def(self.cx).and_then(|def| def.interfaces.result_names);
        if let Some(names) = names.filter(|_| !self.options.generic) {
            names(self.cx, op, &mut |value, name| given.push((value, name.to_owned())));
        }
        given
    }
    fn name_in_loc(&self, loc: Attr) -> Option<String> {
        if self.options.names_from_locations { find_name(self.cx, loc) } else { None }
    }
    fn set(&mut self, body: &Body, value: ValueId, name: Option<String>) {
        let name = match name.filter(|name| !name.is_empty()) {
            Some(name) => ValueName::Text(self.unique(&name)),
            None => {
                self.next.value += 1;
                ValueName::Number(self.next.value - 1)
            }
        };
        self.names(body).values[value.row()] = Some(name);
    }
    fn unique(&mut self, name: &str) -> Box<str> {
        let stem = sanitized(name, "$._-");
        let mut name: Box<str> = stem.as_str().into();
        while self.used.contains(&name) {
            name = format!("{stem}_{}", self.next.conflict).into();
            self.next.conflict += 1;
        }
        self.used.insert(name.clone());
        self.log.push(name.clone());
        name
    }
}

/// The first name in a location.
fn find_name(cx: &Context, loc: Attr) -> Option<String> {
    match cx.location(loc)? {
        Location::Name { name, .. } => Some(cx.text(*name).to_owned()),
        Location::CallSite { callee, caller } => {
            find_name(cx, *callee).or_else(|| find_name(cx, *caller))
        }
        Location::Fused { parts, .. } => parts.iter().find_map(|&part| find_name(cx, part)),
        Location::Unknown | Location::File { .. } => None,
    }
}
