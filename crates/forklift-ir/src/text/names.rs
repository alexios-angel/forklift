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
use crate::dialect::Trait;
use crate::ids::Id as _;

/// A value's name, without the `%`.
#[derive(Clone, Copy)]
pub(super) enum ValueName<'a> {
    Number(u32),
    Text(&'a str),
}

/// The names in one body. Its tables are as long as the body's, but they begin as zeros, which cost
/// nothing where they aren't used. So one operation of a large body can be written fast.
#[derive(Default)]
struct BodyNames {
    /// 0 for a value without a name of its own, `2 n + 1` for the number n and `2 n + 2` for text n.
    values: Vec<u32>,
    texts: Vec<Box<str>>,
    /// The number of each block in its region, which is its name if it was given none.
    blocks: Vec<u32>,
    block_texts: FxHashMap<BlockId, Box<str>>,
    /// Numbers for operations without results, which comments about users need.
    ops: FxHashMap<OpId, u32>,
}

impl BodyNames {
    /// Keeps a text, and gives the entry for a value that has it as its name.
    fn add_text(&mut self, text: Box<str>) -> u32 {
        self.texts.push(text);
        2 * u32::try_from(self.texts.len()).expect("no more names than values")
    }
}

/// The names in a module.
#[derive(Default)]
pub(super) struct Names {
    bodies: FxHashMap<*const Body, BodyNames>,
}

/// Something that has a name in the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Named {
    /// A value.
    Value(ValueId),
    /// A block.
    Block(BlockId),
}

/// Gives a value or a block of a body its name, without the `%` or `^`. It is asked about each once,
/// when the text first needs the name.
pub type GiveName<'n> = dyn FnMut(&Body, Named) -> String + 'n;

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
        namer.names.add_body(op.body);
        namer.name_op(op.body, op.id);
        namer.name_outside(op);
        if op.id == op.body.root() {
            // What is in a module is counted from the start, as in MLIR.
            namer.next = Counters::default();
        }
        let mut open = Vec::new();
        namer.open_regions(op, &mut open);
        while let Some(region) = open.pop() {
            namer.visit(&region, &mut open);
        }
        namer.names
    }
    fn add_body(&mut self, body: &Body) -> &mut BodyNames {
        let (values, blocks) = body.table_sizes();
        self.bodies.entry(body).or_insert_with(|| BodyNames {
            values: vec![0; values],
            blocks: vec![0; blocks],
            ..Default::default()
        })
    }
    /// Whether something has a name of its own.
    pub(super) fn has(&self, body: &Body, about: Named) -> bool {
        match about {
            Named::Value(value) => self.value(body, value).is_some(),
            Named::Block(block) => self.block(body, block).is_some_and(|name| name.1.is_some()),
        }
    }
    /// Gives something its name.
    pub(super) fn give(&mut self, body: &Body, about: Named, name: &str) {
        let names = self.add_body(body);
        match about {
            Named::Value(value) => names.values[value.row()] = names.add_text(name.into()),
            Named::Block(block) => drop(names.block_texts.insert(block, name.into())),
        }
    }
    fn body(&self, body: &Body) -> Option<&BodyNames> {
        self.bodies.get(&std::ptr::from_ref(body))
    }
    /// The name of a value or, if it is one of several results, of the first of them.
    pub(super) fn value(&self, body: &Body, value: ValueId) -> Option<ValueName<'_>> {
        let names = self.body(body)?;
        let entry = *names.values.get(value.row())?;
        let number = entry.checked_sub(1)? / 2;
        let is_text = entry.is_multiple_of(2);
        Some(match is_text {
            true => ValueName::Text(&names.texts[number as usize]),
            false => ValueName::Number(number),
        })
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
    /// The number of a block in its region, and the name that it was given.
    pub(super) fn block(&self, body: &Body, block: BlockId) -> Option<(u32, Option<&str>)> {
        let names = self.body(body)?;
        let text = names.block_texts.get(&block).map(|text| &**text);
        names.blocks.get(block.row()).map(|&number| (number, text))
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
                self.names.add_body(inner.body);
            }
            self.open_regions(inner, open);
        }
    }
    fn names(&mut self, body: &Body) -> &mut BodyNames {
        self.names.bodies.get_mut(&std::ptr::from_ref(body)).expect("a body that was added")
    }
    fn name_region(&mut self, body: &Body, region: RegionId) {
        self.name_blocks(body, body.region_blocks(region), self.block_name(body, region));
        for (value, name) in self.own_arg_names(body, region) {
            let name = self.kept(body, value).unwrap_or(name);
            self.set(body, value, Some(name));
        }
        for (block, number) in body.region_blocks(region).zip(0..) {
            for index in 0..body.args(block).len() {
                self.name_arg(body, block, index, number == 0);
            }
            body.block_ops(block).for_each(|op| self.name_op(body, op));
        }
    }
    /// How the operation around a region names the blocks in it, if it does.
    fn block_name(&self, body: &Body, region: RegionId) -> Option<fn(usize) -> String> {
        let op = body.owner(region).filter(|_| !self.options.generic)?;
        body.op(op).def(self.cx)?.interfaces.block_name
    }
    /// Numbers blocks. One that was given a name keeps it, with a number if another one has it too.
    fn name_blocks(
        &mut self,
        body: &Body,
        blocks: impl Iterator<Item = BlockId>,
        own_name: Option<fn(usize) -> String>,
    ) {
        let mut used = FxHashSet::default();
        for (block, number) in blocks.zip(0..) {
            self.names(body).blocks[block.row()] = number;
            let kept = body.block_name(block).map(|name| self.cx.text(name).to_owned());
            let Some(stem) = kept.or_else(|| Some(own_name?(number as usize))) else { continue };
            let mut later = (1..).map(|number| format!("{stem}_{number}"));
            let mut name = stem.clone();
            while !used.insert(name.clone()) {
                name = later.next().expect("numbers don't end");
            }
            self.names(body).block_texts.insert(block, name.into());
        }
    }
    /// Names the values and blocks that an operation uses and that are outside of it. There are some
    /// if it is written alone. What is inside comes later, so that it gets other names.
    fn name_outside(&mut self, op: OpRef<'_>) {
        let body = op.body;
        let is_open = op.def(self.cx).is_none_or(|def| !def.has(Trait::IsolatedFromAbove));
        let regions = op.regions().iter().filter(|_| is_open);
        let inside = regions.flat_map(|&region| body.ops_inside(region));
        let is_outside = |value: &ValueId| {
            let region = body.home(*value).and_then(|block| body.region_of(block));
            let around = region.and_then(|region| body.owner(region));
            !around.is_some_and(|around| body.encloses(op.id, around))
        };
        for user in std::iter::once(op.id).chain(inside) {
            let outside = body.operands(user).filter(is_outside);
            outside.for_each(|value| self.name_if_new(body, value));
        }
        match op.successors().first().and_then(|&block| body.region_of(block)) {
            Some(region) => {
                self.name_blocks(body, body.region_blocks(region), self.block_name(body, region));
            }
            None => self.name_blocks(body, op.successors().iter().copied(), None),
        }
    }
    fn name_if_new(&mut self, body: &Body, value: ValueId) {
        let (head, _) = self.names.head(body, value);
        if self.names.value(body, head).is_some() {
            return;
        }
        match body.source(value) {
            // All its results get their names, so that each is called what a whole module calls it.
            Source::Op(op) => self.name_op(body, op),
            _ => self.set(body, value, self.kept(body, value)),
        }
    }
    fn name_arg(&mut self, body: &Body, block: BlockId, index: usize, in_entry: bool) {
        let value = body.args(block)[index];
        if self.names(body).values[value.row()] != 0 {
            return;
        }
        let mut name = None;
        if in_entry {
            name = Some(format!("arg{}", self.next.argument));
            self.next.argument += 1;
        }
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
        if self.names(body).values[first.row()] == 0 {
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
        let Some(def) = op.def(self.cx).filter(|_| !self.options.generic) else { return given };
        let mut give = |value, name: &str| given.push((value, name.to_owned()));
        if let Some(names) = def.interfaces.result_names {
            names(self.cx, op, &mut give);
        } else if let Some(shape) = &def.shape {
            shape.name_results(self.cx, op, &mut give);
        }
        if given.is_empty() {
            let named = op.results().map(|value| self.name_by_type(op.body, value));
            given = named.collect::<Option<_>>().unwrap_or_default();
        }
        given
    }
    /// The names that the operation around a region gives to arguments in it. If it gives none, the
    /// types of the arguments of the first block can.
    fn own_arg_names(&self, body: &Body, region: RegionId) -> Vec<(ValueId, String)> {
        let mut given = Vec::new();
        let Some(op) = body.owner(region).filter(|_| !self.options.generic) else { return given };
        let op = OpRef { body, id: op };
        if let Some(names) = op.def(self.cx).and_then(|def| def.interfaces.argument_names) {
            names(self.cx, op, region, &mut |value, name| given.push((value, name.to_owned())));
        }
        if given.is_empty() {
            let args = body.entry(region).map_or(&[][..], |entry| body.args(entry));
            given.extend(args.iter().filter_map(|&arg| self.name_by_type(body, arg)));
        }
        given
    }
    fn name_by_type(&self, body: &Body, value: ValueId) -> Option<(ValueId, String)> {
        Some((value, self.cx.value_name(body.type_of(value))?.to_owned()))
    }
    fn name_in_loc(&self, loc: Attr) -> Option<String> {
        if self.options.names_from_locations { find_name(self.cx, loc) } else { None }
    }
    fn set(&mut self, body: &Body, value: ValueId, name: Option<String>) {
        let entry = if let Some(name) = name.filter(|name| !name.is_empty()) {
            let name = self.unique(&name);
            self.names(body).add_text(name)
        } else {
            self.next.value += 1;
            2 * self.next.value - 1
        };
        self.names(body).values[value.row()] = entry;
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
