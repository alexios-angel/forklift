//! Operations that others refer to by name.
//!
//! The checks and their messages follow `mlir/lib/IR/SymbolTable.cpp` and `SymbolInterfaces.td` of
//! LLVM 23.1.4.

use rustc_hash::FxHashMap;

use crate::body::{Body, OpId, OpRef, RegionId};
use crate::context::Context;
use crate::data::{Attr, AttrData, Str, TypeData};
use crate::dialect::Trait;
use crate::location::Checked;
use crate::replace::{Item, Replacer};
use crate::text::alias::{inside_attr, inside_type};

/// The operations directly inside an operation that have a name.
pub struct SymbolTable<'a> {
    around: OpRef<'a>,
    names: FxHashMap<Str, OpId>,
}

/// The name that an operation has as a symbol.
#[must_use]
pub fn symbol_name(cx: &Context, op: OpRef<'_>) -> Option<Str> {
    match cx.attr_data(op.attr(cx, "sym_name")?) {
        AttrData::String { text, .. } => Some(*text),
        _ => None,
    }
}

/// Whether others can refer to an operation by its name.
#[must_use]
pub fn is_symbol(cx: &Context, op: OpRef<'_>) -> bool {
    let Some(def) = op.def(cx).filter(|def| def.has(Trait::Symbol)) else { return false };
    // Some operations, such as a module, only are symbols when they have a name.
    let mut slots = def.shape.iter().flat_map(|shape| &shape.attrs);
    let is_optional = slots.any(|slot| slot.name == "sym_name" && slot.optional);
    !is_optional || op.attr(cx, "sym_name").is_some()
}

/// Whether the names inside an operation are its own.
#[must_use]
pub fn is_table(cx: &Context, op: OpRef<'_>) -> bool {
    op.def(cx).is_some_and(|def| def.has(Trait::SymbolTable))
}

/// Who can refer to a symbol: `public`, `nested` or `private`.
#[must_use]
pub fn visibility<'a>(cx: &'a Context, op: OpRef<'_>) -> &'a str {
    op.attr(cx, "sym_visibility").and_then(|text| cx.as_str(text)).unwrap_or("public")
}

impl<'a> SymbolTable<'a> {
    /// Collects the names in an operation.
    #[must_use]
    pub fn new(cx: &Context, around: OpRef<'a>) -> Self {
        let mut names = FxHashMap::default();
        for op in ops_directly_in(around) {
            if let Some(name) = symbol_name(cx, around.body.op(op)) {
                names.entry(name).or_insert(op);
            }
        }
        Self { around, names }
    }
    /// The operation with a name.
    #[must_use]
    pub fn get(&self, name: Str) -> Option<OpRef<'a>> {
        self.names.get(&name).map(|&op| self.around.body.op(op))
    }
    /// The operation that a reference means: `@a`, or `@a::@b` for one inside another, which can't
    /// be private.
    #[must_use]
    pub fn find(&self, cx: &Context, reference: Attr) -> Option<OpRef<'a>> {
        self.find_path(cx, reference)?.pop()
    }
    /// The operations that the parts of a reference mean, from the outside in.
    #[must_use]
    pub fn find_path(&self, cx: &Context, reference: Attr) -> Option<Vec<OpRef<'a>>> {
        let (root, nested) = cx.as_symbol(reference)?;
        let mut found = self.get(root)?;
        let mut path = vec![found];
        for &name in nested {
            if !is_table(cx, found) {
                return None;
            }
            found = SymbolTable::new(cx, found).get(name)?;
            if visibility(cx, found) == "private" {
                return None;
            }
            path.push(found);
        }
        Some(path)
    }
}

/// The names that an operation and all inside it use for others, each with who uses it. What is in
/// an operation with names of its own isn't looked at. `None` if an unknown operation may have such.
#[must_use]
pub fn symbol_uses<'a>(cx: &Context, op: OpRef<'a>) -> Option<Vec<(OpRef<'a>, Attr)>> {
    let mut found = Vec::new();
    let mut open = vec![op];
    while let Some(op) = open.pop() {
        add_uses(cx, op, &mut found)?;
        if !is_table(cx, op) {
            open.extend(op.directly_inside());
        }
    }
    Some(found)
}

fn add_uses<'a>(cx: &Context, op: OpRef<'a>, found: &mut Vec<(OpRef<'a>, Attr)>) -> Option<()> {
    if op.regions().len() == 1 && cx.op_dialect(op.name()).is_none() {
        return None;
    }
    let mut open: Vec<_> = op.all_attrs(cx).into_iter().map(|entry| Item::Attr(entry.1)).collect();
    while let Some(item) = open.pop() {
        match item {
            Item::Attr(attr) if cx.as_symbol(attr).is_some() => found.push((op, attr)),
            item => open.extend(inside(cx, item)),
        }
    }
    Some(())
}

/// The attributes and types that another one is made of.
fn inside(cx: &Context, item: Item) -> Vec<Item> {
    let params = match item {
        Item::Attr(attr) => match cx.attr_data(attr) {
            AttrData::Dialect { params, .. } => params,
            _ => return inside_attr(cx, attr, false),
        },
        Item::Type(ty) => match cx.type_data(ty) {
            TypeData::Dialect { params, .. } => params,
            _ => return inside_type(cx, ty),
        },
    };
    params.iter().flatten().map(|&param| Item::Attr(param)).collect()
}

/// Gives a symbol another name, and changes all that refers to it. `table` is an operation with
/// names of its own, and `path` leads from there to the symbol. References outside the table stay
/// as they are.
pub fn rename(cx: &Context, body: &mut Body, table: OpId, path: &[Str], new: &str) {
    let Some((&first, rest)) = path.split_first() else { return };
    let change = |item: Item| {
        let Item::Attr(attr) = item else { return None };
        renamed(cx, attr, path, new).map(Item::Attr)
    };
    let mut replacer = Replacer::new(cx, &change);
    let inner: Vec<_> = ops_directly_in(body.op(table)).collect();
    inner.iter().for_each(|&op| change_uses(cx, body, op, &mut replacer));
    let is_first = |&op: &OpId| symbol_name(cx, body.op(op)) == Some(first);
    let Some(op) = inner.into_iter().find(is_first) else { return };
    let (body, op) = body.where_it_is(op);
    if rest.is_empty() {
        body.set_attr(cx, op, "sym_name", cx.string(new));
    } else {
        rename(cx, body, op, rest, new);
    }
}

/// A reference that goes along a path, with another name at the end of the path.
fn renamed(cx: &Context, reference: Attr, path: &[Str], new: &str) -> Option<Attr> {
    let (root, nested) = cx.as_symbol(reference)?;
    let mut names = [&[root], nested].concat();
    if !names.starts_with(path) {
        return None;
    }
    names[path.len() - 1] = cx.str(new);
    let (root, nested) = (names[0], names[1..].into());
    Some(cx.attr(AttrData::Symbol { root, nested }))
}

fn change_uses(cx: &Context, body: &mut Body, op: OpId, replacer: &mut Replacer<'_>) {
    let (body, op) = body.where_it_is(op);
    let attrs = replacer.attr(body.attrs(op));
    body.set_attrs(op, attrs);
    if let Some(properties) = body.properties(op) {
        body.set_properties(op, Some(replacer.attr(properties)));
    }
    if !is_table(cx, body.op(op)) {
        for inner in ops_directly_in(body.op(op)).collect::<Vec<_>>() {
            change_uses(cx, body, inner, replacer);
        }
    }
}

/// The operations in the blocks of an operation's regions. A stub is given as itself.
pub fn ops_directly_in(op: OpRef<'_>) -> impl Iterator<Item = OpId> + '_ {
    let body = op.body;
    let blocks = op.regions().iter().flat_map(|&region| body.region_blocks(region));
    blocks.flat_map(|block| body.block_ops(block))
}

/// Checks an operation that has a name. `around` is the operation around it.
pub(crate) fn check_symbol(cx: &Context, op: OpRef<'_>, around: Option<OpRef<'_>>) -> Checked {
    let Some(def) = op.def(cx).filter(|def| def.has(Trait::Symbol)) else { return Ok(()) };
    let slot = def.shape.iter().flat_map(|shape| &shape.attrs).find(|slot| slot.name == "sym_name");
    if slot.is_some_and(|slot| slot.optional) && op.attr(cx, "sym_name").is_none() {
        return Ok(());
    }
    if symbol_name(cx, op).is_none() {
        return Err(op.op_error(cx, "requires string attribute 'sym_name'"));
    }
    let visibility = op.attr(cx, "sym_visibility");
    if let Some(given) = visibility {
        let Some(text) = cx.as_str(given) else {
            let message = format!(
                "requires visibility attribute 'sym_visibility' to be a string attribute, but got {}",
                cx.show_attr(given)
            );
            return Err(op.op_error(cx, &message));
        };
        if !matches!(text, "public" | "private" | "nested") {
            let message = format!(
                "visibility expected to be one of [\"public\", \"private\", \"nested\"], but got {}",
                cx.show_attr(given)
            );
            return Err(op.op_error(cx, &message));
        }
    }
    let is_public = visibility.is_none_or(|given| cx.as_str(given) == Some("public"));
    let is_function = def.interfaces.function.is_some();
    if is_function && crate::function::is_external(op) && is_public {
        return Err(op.op_error(cx, "symbol declaration cannot have public visibility"));
    }
    let around = around.and_then(|around| around.def(cx));
    if around.is_some_and(|around| !around.has(Trait::SymbolTable)) {
        return Err(op.op_error(cx, "symbol's parent must have the SymbolTable trait"));
    }
    Ok(())
}

/// Checks the names in an operation and what refers to them. All inside has been checked.
pub(crate) fn check_table(cx: &Context, op: OpRef<'_>) -> Checked {
    let &[region] = op.regions() else {
        let message = "Operations with a 'SymbolTable' must have exactly one region";
        return Err(op.op_error(cx, message));
    };
    if op.body.single_block(region).is_none() {
        let message = "Operations with a 'SymbolTable' must have exactly one block";
        return Err(op.op_error(cx, message));
    }
    let mut seen = FxHashMap::default();
    for inner in ops_directly_in(op).map(|inner| op.body.op(inner)) {
        let Some(name) = symbol_name(cx, inner) else { continue };
        if let Some(first) = seen.insert(name, inner) {
            let message = format!("redefinition of symbol named '{}'", cx.text(name));
            let note = "see existing symbol definition here";
            return Err(inner.error(cx, &message).note(first.loc(), note));
        }
    }
    check_uses(cx, op, &SymbolTable::new(cx, op))
}

fn regions_of(op: OpRef<'_>) -> Vec<(&Body, RegionId)> {
    op.regions().iter().map(|&region| (op.body, region)).collect()
}

/// Checks the names that operations inside use, except in those with a table of their own.
fn check_uses(cx: &Context, around: OpRef<'_>, table: &SymbolTable<'_>) -> Checked {
    let has_own_table = |op: &OpRef<'_>| is_table(cx, *op);
    let mut open = regions_of(around);
    while let Some((body, region)) = open.pop() {
        let ops = body.region_blocks(region).flat_map(|block| body.block_ops(block));
        let ops: Vec<_> = ops.map(|op| body.op(op)).collect();
        ops.iter().try_for_each(|&op| check_uses_of(cx, op, table))?;
        open.extend(ops.into_iter().filter(|op| !has_own_table(op)).flat_map(regions_of));
    }
    Ok(())
}

fn check_uses_of(cx: &Context, op: OpRef<'_>, table: &SymbolTable<'_>) -> Checked {
    if let Some(check) = op.def(cx).and_then(|def| def.interfaces.symbol_uses) {
        check(cx, op, table)?;
    }
    for &(_, value) in cx.entries(op.body.attrs(op.id)) {
        let AttrData::Dialect { definition, params } = cx.attr_data(value) else { continue };
        if let Some(check) = cx.attr_def(*definition).1.symbol_uses {
            check(cx, op, params, table)?;
        }
    }
    Ok(())
}
