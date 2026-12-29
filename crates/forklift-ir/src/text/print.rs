//! Writes modules, types and attributes as MLIR does.
//!
//! The rules are those of `mlir/lib/IR/AsmPrinter.cpp` in LLVM 23.1.4.

use std::fmt::{Display, Write as _};

use rustc_hash::FxHashMap;

use super::alias::{Aliases, Collector, inside_attr, inside_type, is_identity};
use super::lex::group_end;
use super::names::{GiveName, Named, Names, ValueName};
use super::ops::STAND_IN;
use super::{write_name, write_quoted};
use crate::body::{BlockId, Body, OpId, OpRef, RegionId, ValueId};
use crate::context::Context;
use crate::data::{Attr, AttrData, DYNAMIC, Location, OpName, Params, Sign, Str, Type, TypeData};
use crate::dialect::{Dialect, ParamDef, Trait};
use crate::float::Float;
use crate::int::Int;
use crate::location::Loc;
use crate::replace::Item;
use crate::verify::{is_right, verify_alone};

/// How to write a module. The fields do what `mlir-opt`'s options of the same meaning do.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // Each is an option of its own on the command line.
pub struct PrintOptions {
    /// Writes every operation as `"name"(...)`.
    pub generic: bool,
    /// Writes where things came from.
    pub locations: bool,
    /// Writes locations for people; they can't be read again.
    pub pretty_locations: bool,
    /// Writes everything in full, without short names for attributes and types.
    pub local_scope: bool,
    /// Writes `{...}` for each region.
    pub skip_regions: bool,
    /// Adds comments that tell who uses each value.
    pub value_users: bool,
    /// Writes properties among the other attributes, as it was done before there were any. This is
    /// only for the generic form.
    pub properties_as_attributes: bool,
    /// Uses each number once in the whole module.
    pub unique_ids: bool,
    /// Names values after their locations.
    pub names_from_locations: bool,
    /// Writes the module's own syntax without checking first that the module is right.
    pub assume_verified: bool,
    /// If something is wrong, writes only the operations that are wrong in the generic form, and not
    /// all of them. `mlir-opt` has nothing like it.
    pub keep_syntax_of_right_ones: bool,
    /// Leaves out the numbers of `dense` attributes with more elements than this.
    pub elide_elements_over: Option<usize>,
    /// Writes `dense` attributes with more elements than this in hexadecimal.
    pub hex_elements_over: Option<usize>,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            generic: false,
            locations: false,
            pretty_locations: false,
            local_scope: false,
            skip_regions: false,
            value_users: false,
            properties_as_attributes: false,
            unique_ids: false,
            names_from_locations: false,
            assume_verified: false,
            keep_syntax_of_right_ones: false,
            elide_elements_over: None,
            hex_elements_over: Some(100),
        }
    }
}

/// Whether to write the type after an attribute's value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypeSuffix {
    /// Always.
    Write,
    /// Not where the reader would guess it: `i64` and `f64`.
    WriteUnlessUsual,
    /// Never.
    Omit,
}

/// Writes text. A dialect's own syntax is written through it too.
///
/// A module is gone through twice: first only to find which attributes and types need a short name,
/// then to write it. Both use the same functions, so a dialect's syntax is described once.
pub struct Printer<'a> {
    cx: &'a Context,
    options: PrintOptions,
    out: String,
    indent: usize,
    /// The body whose operations are being written.
    body: Option<&'a Body>,
    names: Names,
    /// Gives the names, if they don't come from the module alone.
    given: Option<&'a mut GiveName<'a>>,
    /// Whether to check each operation before its own syntax is used.
    checks_each: bool,
    aliases: Aliases,
    /// Is there on the first way through.
    collector: Option<Collector>,
    distinct: FxHashMap<u64, usize>,
    /// The name of the operations that stand in for a value that was used and never made. This is set
    /// where such a value counts as none at all. In a message it is a value without a name.
    stand_in: Option<OpName>,
    /// The dialects whose name can be left out, the innermost last.
    default_dialects: Vec<&'a str>,
}

/// Writes an operation and all in it, as a file has it.
#[must_use]
pub fn print_op(cx: &Context, op: OpRef<'_>, options: &PrintOptions) -> String {
    let mut options = options.clone();
    // An operation's own syntax can leave out what is wrong with it, or fail to show it.
    let is_wrong = !options.assume_verified && !options.generic && !is_right(cx, op);
    options.generic |= is_wrong && !options.keep_syntax_of_right_ones;
    let options = &options;
    let mut printer = Printer::new(cx, options.clone());
    printer.checks_each = is_wrong;
    if !options.local_scope {
        printer.collector = Some(Collector::default());
        printer.collect_op(op);
        printer.aliases = printer.collector.take().unwrap_or_default().finish();
        printer.out.clear();
    }
    printer.names = Names::new(cx, options, op);
    printer.stand_in = Some(cx.name(STAND_IN));
    printer.list_aliases(false);
    printer.full_op(op.body, op.id);
    printer.text("\n");
    printer.list_aliases(true);
    printer.out
}

/// Writes a part of a body for a larger text, which gives the names. No attribute or type gets a short
/// name.
pub fn print_part<'a>(
    cx: &'a Context,
    body: &'a Body,
    options: PrintOptions,
    name: &'a mut GiveName<'a>,
    write: impl FnOnce(&mut Printer<'a>),
) -> String {
    let mut printer = Printer::new(cx, options);
    printer.stand_in = Some(cx.name(STAND_IN));
    printer.body = Some(body);
    printer.given = Some(name);
    printer.checks_each = true;
    write(&mut printer);
    printer.out
}

/// Writes one operation for a message: in the generic form, with the names that its values have in
/// the isolated operation around it.
pub(crate) fn show_op(cx: &Context, op: OpRef<'_>) -> String {
    let options = PrintOptions {
        generic: true,
        local_scope: true,
        elide_elements_over: Some(16),
        ..cx.print_options().clone()
    };
    let is_isolated =
        |op: &OpRef<'_>| op.def(cx).is_some_and(|def| def.has(Trait::IsolatedFromAbove));
    let mut scope = op;
    while !is_isolated(&scope)
        && let Some(parent) = scope.parent()
    {
        scope = parent;
    }
    let mut printer = Printer::new(cx, options);
    printer.names = Names::new(cx, &printer.options, scope);
    printer.full_op(op.body, op.id);
    printer.out
}

impl Context {
    /// An attribute as text.
    #[must_use]
    pub fn show_attr(&self, attr: Attr) -> String {
        let mut printer = Printer::new(self, PrintOptions::default());
        printer.attr(attr);
        printer.out
    }
    /// An attribute as text, without its type.
    #[must_use]
    pub fn show_attr_without_type(&self, attr: Attr) -> String {
        let mut printer = Printer::new(self, PrintOptions::default());
        printer.attr_with(attr, TypeSuffix::Omit);
        printer.out
    }
    /// A type as text.
    #[must_use]
    pub fn show_type(&self, ty: Type) -> String {
        let mut printer = Printer::new(self, PrintOptions::default());
        printer.ty(ty);
        printer.out
    }
    /// A type as messages show it.
    #[must_use]
    pub fn quoted(&self, ty: Type) -> String {
        format!("'{}'", self.show_type(ty))
    }
}

impl<'a> Printer<'a> {
    fn new(cx: &'a Context, options: PrintOptions) -> Self {
        Self {
            cx,
            options,
            out: String::new(),
            indent: 0,
            body: None,
            names: Names::default(),
            given: None,
            checks_each: false,
            aliases: Aliases::default(),
            collector: None,
            distinct: FxHashMap::default(),
            stand_in: None,
            default_dialects: vec!["builtin"],
        }
    }
    /// The context of what is written.
    #[must_use]
    pub fn context(&self) -> &'a Context {
        self.cx
    }

    // ---- Small pieces ---------------------------------------------------------------------------

    /// Writes a text as it is.
    pub fn text(&mut self, text: &str) {
        self.out.push_str(text);
    }
    /// Whether a function writes anything.
    pub(crate) fn writes(&mut self, write: impl FnOnce(&mut Self)) -> bool {
        let before = self.out.len();
        write(self);
        self.out.len() != before
    }
    /// What a function writes, which is taken back.
    pub fn text_of(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let before = self.out.len();
        write(self);
        self.out.split_off(before)
    }
    fn show(&mut self, what: impl Display) {
        let _ = write!(self.out, "{what}");
    }
    /// Writes a text in quotes.
    pub fn quoted(&mut self, text: &str) {
        write_quoted(&mut self.out, text);
    }
    /// Writes `@name`.
    pub fn symbol(&mut self, name: &str) {
        self.text("@");
        write_name(&mut self.out, name);
    }
    /// Writes things with a comma between them.
    pub fn list<T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut each: impl FnMut(&mut Self, T),
    ) {
        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                self.text(", ");
            }
            each(self, item);
        }
    }
    /// Begins the lines that follow further in, or with a negative number less far in.
    pub fn indent(&mut self, by: isize) {
        self.indent = self.indent.saturating_add_signed(by);
    }
    /// Ends a line inside an operation.
    pub fn line_inside(&mut self) {
        self.new_line();
        self.spaces();
    }
    /// Whether this is the first way through, which only looks for what gets a short name.
    pub(crate) fn is_collecting(&self) -> bool {
        self.collector.is_some()
    }
    /// Writes the short name of an attribute, if it has one.
    pub(crate) fn alias_of(&mut self, attr: Attr) -> bool {
        self.alias(Item::Attr(attr))
    }
    /// Writes the short name of a type, if it has one.
    pub(crate) fn alias_of_type(&mut self, ty: Type) -> bool {
        self.alias(Item::Type(ty))
    }
    /// Writes the numbers of an `array<...>` attribute as `[1, 2]`.
    pub(super) fn numbers(&mut self, attr: Attr) {
        let AttrData::DenseArray { element, count, bytes } = self.cx.attr_data(attr) else {
            return self.attr(attr);
        };
        let size = bytes.len().checked_div(*count).unwrap_or(0);
        self.text("[");
        self.list(0..*count, |p, at| p.element(*element, &bytes[at * size..][..size]));
        self.text("]");
    }
    fn new_line(&mut self) {
        self.out.push('\n');
    }
    fn spaces(&mut self) {
        self.out.extend(std::iter::repeat_n(' ', self.indent));
    }
    /// Writes a size, or `?` for one that isn't known.
    fn size(&mut self, size: i64) {
        if size == DYNAMIC { self.text("?") } else { self.show(size) }
    }

    // ---- Short names ----------------------------------------------------------------------------

    fn list_aliases(&mut self, deferred: bool) {
        let list = self.aliases.list.iter();
        let chosen = list.filter(|alias| alias.deferred == deferred);
        for (item, name) in chosen.map(|a| (a.item, a.name.clone())).collect::<Vec<_>>() {
            match item {
                Item::Attr(attr) => {
                    self.show(format_args!("#{name} = "));
                    self.attr_in_full(attr, TypeSuffix::Write);
                }
                Item::Type(ty) => {
                    self.show(format_args!("!{name} = "));
                    self.type_in_full(ty);
                }
            }
            self.new_line();
        }
    }
    /// Writes the short name of an attribute or type, if it has one.
    fn alias(&mut self, item: Item) -> bool {
        let Some(alias) = self.aliases.get(item) else { return false };
        self.out.push(if matches!(item, Item::Attr(_)) { '#' } else { '!' });
        self.out.push_str(&alias.name);
        true
    }
    /// On the first way through, notes an item and what is in it.
    fn collect(&mut self, item: Item, deferred: bool, suffix: TypeSuffix) {
        let cx = self.cx;
        let Some(collector) = &mut self.collector else { return };
        if !collector.open(cx, item, deferred) {
            return;
        }
        // A declared one knows itself what it shows.
        if let Some(((dialect, def), params)) = declared(cx, item) {
            self.declared_params(dialect, def, params);
        }
        let inside = match item {
            Item::Attr(attr) => inside_attr(cx, attr, suffix == TypeSuffix::Omit),
            Item::Type(ty) => inside_type(cx, ty),
        };
        for inner in inside {
            self.collect(inner, false, TypeSuffix::Write);
        }
        if let Some(collector) = &mut self.collector {
            collector.close(item);
        }
    }
    /// Notes what one operation will show, in MLIR's order: the regions of a generic operation come
    /// before its own types.
    fn collect_op(&mut self, op: OpRef<'a>) {
        if self.options.locations {
            self.collect(Item::Attr(op.loc().to_attr(self.cx)), true, TypeSuffix::Write);
        }
        let own = op.def(self.cx).filter(|def| !def.print_is_foreign);
        if let Some(print) = own.and_then(|def| def.print.as_ref())
            && !self.is_generic(op)
        {
            let around = self.body.replace(op.body);
            print(self, op);
            self.body = around;
            return;
        }
        if !self.options.skip_regions {
            for &region in op.regions() {
                self.collect_region(op.body, region, true);
            }
        }
        for ty in op.operand_types().chain(op.result_types()) {
            self.ty(ty);
        }
        for entry in op.all_attrs(self.cx) {
            self.attr(entry.1);
        }
    }
    fn collect_region(&mut self, body: &'a Body, region: RegionId, with_args: bool) {
        for (index, block) in body.region_blocks(region).enumerate() {
            self.collect_block(body, block, with_args || index > 0);
        }
    }
    fn collect_block(&mut self, body: &'a Body, block: BlockId, with_args: bool) {
        let args = if with_args { body.args(block) } else { &[] };
        for (index, &arg) in args.iter().enumerate() {
            self.ty(body.type_of(arg));
            self.collect_loc(body.arg_loc(block, index));
        }
        body.block_ops(block).for_each(|op| self.collect_op(body.op(op)));
    }
    fn collect_loc(&mut self, loc: Loc) {
        if self.options.locations {
            self.collect(Item::Attr(loc.to_attr(self.cx)), false, TypeSuffix::Write);
        }
    }

    // ---- Attributes -----------------------------------------------------------------------------

    /// Writes an attribute.
    pub fn attr(&mut self, attr: Attr) {
        self.attr_with(attr, TypeSuffix::Write);
    }
    /// Writes the short name of an attribute, such as `#map`, if it has one. Tells whether it has.
    pub fn attr_name(&mut self, attr: Attr) -> bool {
        // On the first way through nobody knows yet, so it is noted that the text wants one.
        if self.is_collecting() {
            self.attr(attr);
            return true;
        }
        self.alias_of(attr)
    }
    /// Writes an attribute with or without its type.
    pub fn attr_with(&mut self, attr: Attr, suffix: TypeSuffix) {
        if self.collector.is_some() {
            self.collect(Item::Attr(attr), false, suffix);
        } else if !self.alias(Item::Attr(attr)) {
            self.attr_in_full(attr, suffix);
        }
    }
    fn attr_in_full(&mut self, attr: Attr, suffix: TypeSuffix) {
        let cx = self.cx;
        let is_usual = match cx.attr_data(attr) {
            AttrData::Integer { ty: Type::I1, value } => {
                return self.text(if value.is_zero() { "false" } else { "true" });
            }
            AttrData::Integer { ty, value } => {
                self.int_attr(value, *ty);
                *ty == Type::I64
            }
            AttrData::Float { ty, .. } => {
                let (text, hex) = cx.as_float(attr).map(Float::text).unwrap_or_default();
                self.text(&text);
                *ty == Type::F64 && !hex
            }
            AttrData::Dialect { definition, params } => {
                let (dialect, def) = cx.attr_def(*definition);
                let text = self.apart(|p| p.declared(dialect, def, params));
                self.dialect_symbol('#', &dialect.name, &text);
                false
            }
            _ if self.typed_elements(attr) => return,
            _ => {
                self.attr_body(attr);
                false
            }
        };
        if suffix == TypeSuffix::Omit || is_usual && suffix == TypeSuffix::WriteUnlessUsual {
            return;
        }
        if let Some(ty) = cx.attr_type(attr).filter(|&ty| ty != Type::NONE) {
            self.text(" : ");
            self.ty(ty);
        }
    }
    /// Writes an attribute that isn't a number, without its type.
    fn attr_body(&mut self, attr: Attr) {
        let cx = self.cx;
        match cx.attr_data(attr) {
            AttrData::Unit => self.text("unit"),
            AttrData::String { text, .. } => self.quoted(cx.text(*text)),
            AttrData::Array(items) => {
                self.text("[");
                self.list(items, |p, &item| p.attr_with(item, TypeSuffix::WriteUnlessUsual));
                self.text("]");
            }
            AttrData::Dict(entries) => self.dict(entries),
            AttrData::Type(ty) => self.ty(*ty),
            AttrData::Symbol { root, nested } => self.symbol_path(*root, nested),
            AttrData::Opaque { dialect, text, .. } => {
                self.dialect_symbol('#', cx.text(*dialect), cx.text(*text));
            }
            AttrData::Location(location) => self.location(location),
            _ => self.elements_attr(attr),
        }
    }
    fn symbol_path(&mut self, root: Str, nested: &[Str]) {
        self.symbol(self.cx.text(root));
        for &name in nested {
            self.text("::");
            self.symbol(self.cx.text(name));
        }
    }
    /// Writes an attribute of numbers, or a map or set, without its type.
    fn elements_attr(&mut self, attr: Attr) {
        match self.cx.attr_data(attr) {
            AttrData::Map(map) => self.show(format_args!("affine_map<{map}>")),
            AttrData::Set(set) => self.show(format_args!("affine_set<{set}>")),
            AttrData::Strided { offset, strides } => self.strided(*offset, strides),
            AttrData::Distinct { id, value } => self.distinct_attr(*id, *value),
            AttrData::Sparse { indices, values, .. } => self.sparse(*indices, *values),
            AttrData::Resource { key, .. } => {
                self.text("dense_resource<");
                write_name(&mut self.out, self.cx.text(*key));
                self.text(">");
            }
            _ => self.dense_elements(attr),
        }
    }
    fn dense_elements(&mut self, attr: Attr) {
        match self.cx.attr_data(attr) {
            AttrData::DenseArray { element, count, bytes } => {
                self.dense_array(*element, *count, bytes);
            }
            AttrData::Dense { ty, bytes } => {
                let splat = bytes.len() == self.element_bytes(*ty);
                self.dense_attr(*ty, splat, |p| p.dense(*ty, bytes, true));
            }
            AttrData::DenseStrings { ty, texts } => {
                let (cx, splat) = (self.cx, texts.len() == 1);
                let one = |p: &mut Self, index: usize| p.quoted(cx.text(texts[index]));
                let shape = cx.shape(*ty).unwrap_or(&[]);
                self.dense_attr(*ty, splat, |p| p.nested(shape, splat, one));
            }
            other => unreachable!("{other:?} is written elsewhere"),
        }
    }
    /// Writes `dense<tensor<2x!a.b> : [1 : i32, 2 : i32]>`, if the elements aren't numbers.
    fn typed_elements(&mut self, attr: Attr) -> bool {
        let cx = self.cx;
        let AttrData::Dense { ty, bytes } = cx.attr_data(attr) else { return false };
        let is_splat = bytes.len() == self.element_bytes(*ty);
        if stored_as(cx, cx.scalar_type(*ty)).is_none() || self.is_elided(*ty, is_splat) {
            return false;
        }
        let elements = cx.elements(attr).unwrap_or_default();
        self.text("dense<");
        self.ty(*ty);
        self.text(" : ");
        self.nested(cx.shape(*ty).unwrap_or(&[]), is_splat, |p, at| p.attr(elements[at]));
        self.text(">");
        true
    }
    fn dense_attr(&mut self, ty: Type, splat: bool, write: impl FnOnce(&mut Self)) {
        if self.is_elided(ty, splat) {
            return self.text("dense_resource<__elided__>");
        }
        self.text("dense<");
        write(self);
        self.text(">");
    }
    fn distinct_attr(&mut self, id: u64, value: Attr) {
        let next = self.distinct.len();
        let number = *self.distinct.entry(id).or_insert(next);
        self.show(format_args!("distinct[{number}]<"));
        if value != Attr::UNIT {
            self.attr(value);
        }
        self.text(">");
    }
    fn strided(&mut self, offset: i64, strides: &[i64]) {
        self.text("strided<[");
        self.list(strides, |p, &stride| p.size(stride));
        self.text("]");
        if offset != 0 {
            self.text(", offset: ");
            self.size(offset);
        }
        self.text(">");
    }
    /// Writes something to a text of its own.
    fn apart(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let before = std::mem::take(&mut self.out);
        write(self);
        std::mem::replace(&mut self.out, before)
    }
    fn declared(&mut self, dialect: &Dialect, def: &ParamDef, params: &Params) {
        self.text(&def.name);
        self.declared_params(dialect, def, params);
    }
    /// Writes `#dialect.text` or, if the text isn't a name with an optional `<...>`,
    /// `#dialect<text>`. MLIR also writes `#dialect.a<b>, c<d>`, and then can't read it.
    fn dialect_symbol(&mut self, mark: char, dialect: &str, text: &str) {
        self.out.push(mark);
        self.text(dialect);
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_';
        let rest = text.trim_start_matches(is_name);
        let is_group =
            || rest.starts_with('<') && group_end(rest, 0).is_ok_and(|end| end == rest.len());
        let simple =
            text.starts_with(|c: char| c.is_ascii_alphabetic()) && (rest.is_empty() || is_group());
        // MLIR writes `<a->` for the text `a-`, and then can't read it: `->` is an arrow.
        if simple || text.ends_with('-') {
            self.show(format_args!(".{text}"));
        } else {
            self.show(format_args!("<{text}>"));
        }
    }
    fn dict(&mut self, entries: &[(Str, Attr)]) {
        self.text("{");
        self.list(entries, |p, &(name, value)| {
            write_name(&mut p.out, p.cx.text(name));
            if value != Attr::UNIT {
                p.text(" = ");
                p.attr(value);
            }
        });
        self.text("}");
    }
    /// Writes ` {...}` with the entries that aren't left out, and nothing if there are none.
    pub fn optional_dict(&mut self, entries: &[(Str, Attr)], keyword: bool, leave_out: &[&str]) {
        let cx = self.cx;
        let shown: Vec<_> =
            entries.iter().filter(|e| !leave_out.contains(&cx.text(e.0))).copied().collect();
        if shown.is_empty() {
            return;
        }
        if self.collector.is_some() {
            shown.into_iter().for_each(|entry| self.attr(entry.1));
            return;
        }
        self.text(if keyword { " attributes " } else { " " });
        self.dict(&shown);
    }
    fn int(&mut self, value: &Int, ty: Type) {
        match self.cx.type_data(ty) {
            TypeData::Integer { width: 1, .. } => {
                self.text(if value.is_zero() { "false" } else { "true" });
            }
            TypeData::Integer { sign: Sign::Unsigned, .. } => self.show(value.unsigned()),
            _ => self.show(value.signed()),
        }
    }
    /// An `si1` alone is written as a number, unlike one in a `dense`.
    fn int_attr(&mut self, value: &Int, ty: Type) {
        match self.cx.type_data(ty) {
            TypeData::Integer { sign: Sign::Unsigned, .. } => self.show(value.unsigned()),
            _ => self.show(value.signed()),
        }
    }

    // ---- Elements -------------------------------------------------------------------------------

    /// How many bytes an element takes in a `dense` attribute.
    fn element_bytes(&self, ty: Type) -> usize {
        element_size(self.cx, self.cx.scalar_type(ty)).unwrap_or(1)
    }
    fn is_elided(&self, ty: Type, splat: bool) -> bool {
        let limit = self.options.elide_elements_over;
        !splat && limit.is_some_and(|limit| element_count(self.cx, ty) > limit)
    }
    fn dense_array(&mut self, element: Type, count: usize, bytes: &[u8]) {
        self.text("array<");
        self.ty(element);
        if let Some(size) = bytes.len().checked_div(count) {
            self.text(": ");
            self.list(0..count, |p, at| p.element(element, &bytes[at * size..][..size]));
        }
        self.text(">");
    }
    fn dense(&mut self, ty: Type, bytes: &[u8], allow_hex: bool) {
        let element = self.cx.scalar_type(ty);
        let size = self.element_bytes(ty);
        let splat = bytes.len() == size;
        let limit = self.options.hex_elements_over.filter(|_| allow_hex && !splat);
        if limit.is_some_and(|limit| element_count(self.cx, ty) > limit) {
            self.text("\"0x");
            for byte in bytes {
                self.show(format_args!("{byte:02X}"));
            }
            self.text("\"");
            return;
        }
        let shape = self.cx.shape(ty).unwrap_or(&[]);
        self.nested(shape, splat, |p, at| p.element(element, &bytes[at * size..][..size]));
    }
    fn element(&mut self, ty: Type, bytes: &[u8]) {
        match self.cx.type_data(ty) {
            TypeData::Complex(part) => {
                let (real, imaginary) = bytes.split_at(bytes.len() / 2);
                self.text("(");
                self.element(*part, real);
                self.text(",");
                self.element(*part, imaginary);
                self.text(")");
            }
            TypeData::Float(kind) => {
                let bits = Int::from_bytes(kind.bits(), bytes).low_u128();
                self.text(&Float::from_bits(*kind, bits).text().0);
            }
            _ => self.int(&Int::from_bytes(self.cx.width(ty).unwrap_or(64), bytes), ty),
        }
    }
    /// Writes elements in the brackets of a shape. One element that stands for all has none.
    fn nested(&mut self, shape: &[i64], splat: bool, mut each: impl FnMut(&mut Self, usize)) {
        if splat {
            each(self, 0);
            return;
        }
        for at in 0..count(shape) {
            // How many dimensions begin at this element, and how many end after it.
            let (mut step, mut begin, mut end) = (1, 0, 0);
            for size in shape.iter().rev() {
                step *= usize::try_from(*size).unwrap_or(1);
                begin += usize::from(at % step == 0);
                end += usize::from((at + 1) % step == 0);
            }
            if at > 0 {
                self.text(", ");
            }
            self.out.extend(std::iter::repeat_n('[', begin));
            each(self, at);
            self.out.extend(std::iter::repeat_n(']', end));
        }
    }
    fn sparse(&mut self, indices: Attr, values: Attr) {
        let cx = self.cx;
        let (AttrData::Dense { ty, bytes }, values) = (cx.attr_data(indices), cx.attr_data(values))
        else {
            return;
        };
        let elided = match values {
            AttrData::Dense { ty, bytes } => {
                self.is_elided(*ty, bytes.len() == self.element_bytes(*ty))
            }
            AttrData::DenseStrings { ty, texts } => self.is_elided(*ty, texts.len() == 1),
            _ => false,
        };
        if elided || self.is_elided(*ty, bytes.len() == self.element_bytes(*ty)) {
            self.text("dense_resource<__elided__>");
            return;
        }
        self.text("sparse<");
        if element_count(cx, *ty) != 0 {
            self.dense(*ty, bytes, false);
            self.text(", ");
            match values {
                AttrData::Dense { ty, bytes } => self.dense(*ty, bytes, true),
                AttrData::DenseStrings { ty, texts } => {
                    let one = |p: &mut Self, index: usize| p.quoted(cx.text(texts[index]));
                    self.nested(cx.shape(*ty).unwrap_or(&[]), texts.len() == 1, one);
                }
                _ => {}
            }
        }
        self.text(">");
    }

    // ---- Locations ------------------------------------------------------------------------------

    /// Writes ` loc(...)`, if locations are asked for.
    pub fn trailing_loc(&mut self, loc: Loc, may_alias: bool) {
        if !self.options.locations {
            return;
        }
        let attr = loc.to_attr(self.cx);
        if self.collector.is_some() {
            self.collect(Item::Attr(attr), false, TypeSuffix::Write);
            return;
        }
        self.text(" ");
        let Some(location) = self.cx.location(attr) else { return };
        if self.options.pretty_locations
            || !may_alias
            || self.aliases.get(Item::Attr(attr)).is_none()
        {
            self.location(location);
        } else {
            self.text("loc(");
            self.alias(Item::Attr(attr));
            self.text(")");
        }
    }
    fn location(&mut self, location: &Location) {
        if self.options.pretty_locations {
            self.location_parts(location);
        } else {
            self.text("loc(");
            self.location_parts(location);
            self.text(")");
        }
    }
    fn inner_location(&mut self, attr: Attr) {
        if !self.alias(Item::Attr(attr))
            && let Some(location) = self.cx.location(attr)
        {
            self.location_parts(location);
        }
    }
    fn location_parts(&mut self, location: &Location) {
        let (cx, pretty) = (self.cx, self.options.pretty_locations);
        match location {
            Location::Unknown => self.text(if pretty { "[unknown]" } else { "unknown" }),
            Location::File { name, start, end } => {
                if pretty {
                    self.text(cx.text(*name))
                } else {
                    self.quoted(cx.text(*name))
                }
                self.file_range(*start, *end);
            }
            Location::Name { name, child } => {
                self.quoted(cx.text(*name));
                if *child != Attr::UNKNOWN {
                    self.text("(");
                    self.inner_location(*child);
                    self.text(")");
                }
            }
            Location::CallSite { callee, caller } => self.call_site(*callee, *caller),
            Location::Fused { parts, metadata } => {
                if !pretty {
                    self.text("fused");
                }
                if let Some(metadata) = metadata {
                    self.text("<");
                    self.attr(*metadata);
                    self.text(">");
                }
                self.text("[");
                self.list(parts, |p, &part| p.inner_location(part));
                self.text("]");
            }
        }
    }

    fn file_range(&mut self, start: (u32, u32), end: (u32, u32)) {
        self.show(format_args!(":{}:{}", start.0, start.1));
        if start.0 != end.0 {
            self.show(format_args!(" to {}:{}", end.0, end.1));
        } else if start.1 != end.1 {
            self.show(format_args!(" to :{}", end.1));
        }
    }
    fn call_site(&mut self, callee: Attr, caller: Attr) {
        let (cx, pretty) = (self.cx, self.options.pretty_locations);
        if !pretty {
            self.text("callsite(");
        }
        self.inner_location(callee);
        let named = matches!(cx.location(callee), Some(Location::Name { .. }))
            && matches!(cx.location(caller), Some(Location::File { .. }));
        if pretty && !named {
            self.new_line();
        }
        self.text(" at ");
        self.inner_location(caller);
        if !pretty {
            self.text(")");
        }
    }

    // ---- Types ----------------------------------------------------------------------------------

    /// Writes a type.
    pub fn ty(&mut self, ty: Type) {
        if self.collector.is_some() {
            self.collect(Item::Type(ty), false, TypeSuffix::Write);
        } else if !self.alias(Item::Type(ty)) {
            self.type_in_full(ty);
        }
    }
    /// Writes types with a comma between them.
    pub fn types(&mut self, types: impl IntoIterator<Item = Type>) {
        self.list(types, |p, ty| p.ty(ty));
    }
    /// Writes `(inputs) -> results`.
    pub fn function_type(
        &mut self,
        inputs: impl IntoIterator<Item = Type>,
        results: impl ExactSizeIterator<Item = Type> + Clone,
    ) {
        self.text("(");
        self.types(inputs);
        self.text(") -> ");
        self.results(results);
    }
    /// Writes sizes such as `4x?x8`.
    pub fn sizes(&mut self, sizes: &[i64]) {
        for (at, &size) in sizes.iter().enumerate() {
            self.text(if at == 0 { "" } else { "x" });
            self.size(size);
        }
    }
    fn dimensions(&mut self, shape: &[i64]) {
        for &size in shape {
            self.size(size);
            self.text("x");
        }
    }
    fn after_comma(&mut self, attr: Option<Attr>, suffix: TypeSuffix) {
        if let Some(attr) = attr {
            self.text(", ");
            self.attr_with(attr, suffix);
        }
    }
    fn type_in_full(&mut self, ty: Type) {
        let cx = self.cx;
        match cx.type_data(ty) {
            TypeData::Index => self.text("index"),
            TypeData::None => self.text("none"),
            TypeData::Token => self.text("token"),
            TypeData::Integer { width, sign } => {
                self.text(match sign {
                    Sign::None => "i",
                    Sign::Signed => "si",
                    Sign::Unsigned => "ui",
                });
                self.show(width);
            }
            TypeData::Float(kind) => self.text(kind.name()),
            TypeData::Complex(element) => {
                self.text("complex<");
                self.ty(*element);
                self.text(">");
            }
            TypeData::Opaque { dialect, text } => {
                self.dialect_symbol('!', cx.text(*dialect), cx.text(*text));
            }
            TypeData::Dialect { definition, params } => {
                let (dialect, def) = cx.type_def(*definition);
                let text = self.apart(|p| p.declared(dialect, def, params));
                self.dialect_symbol('!', &dialect.name, &text);
            }
            _ => self.compound_type(ty),
        }
    }
    fn compound_type(&mut self, ty: Type) {
        match self.cx.type_data(ty) {
            TypeData::Function { inputs, results } => {
                self.function_type(inputs.iter().copied(), results.iter().copied());
            }
            TypeData::Tuple(items) => {
                self.text("tuple<");
                self.types(items.iter().copied());
                self.text(">");
            }
            TypeData::Vector { shape, scalable, element } => {
                self.text("vector<");
                for (size, scalable) in shape.iter().zip(scalable) {
                    let (open, close) = if *scalable { ("[", "]") } else { ("", "") };
                    self.show(format_args!("{open}{size}{close}x"));
                }
                self.ty(*element);
                self.text(">");
            }
            _ => {
                self.shaped_type(ty);
                self.text(">");
            }
        }
    }
    /// Writes a tensor or memref up to its last bracket.
    fn shaped_type(&mut self, ty: Type) {
        let cx = self.cx;
        match cx.type_data(ty) {
            TypeData::Tensor { shape, element, encoding } => {
                self.text("tensor<");
                self.dimensions(shape);
                self.ty(*element);
                self.after_comma(*encoding, TypeSuffix::Write);
            }
            TypeData::UnrankedTensor { element } => {
                self.text("tensor<*x");
                self.ty(*element);
            }
            TypeData::MemRef { shape, element, layout, space } => {
                self.text("memref<");
                self.dimensions(shape);
                self.ty(*element);
                let layout = Some(*layout).filter(|&layout| !is_identity(cx, layout));
                self.after_comma(layout, TypeSuffix::WriteUnlessUsual);
                self.after_comma(*space, TypeSuffix::WriteUnlessUsual);
            }
            TypeData::UnrankedMemRef { element, space } => {
                self.text("memref<*x");
                self.ty(*element);
                self.after_comma(*space, TypeSuffix::WriteUnlessUsual);
            }
            other => unreachable!("{other:?} is written elsewhere"),
        }
    }

    // ---- Operations -----------------------------------------------------------------------------

    /// The body that holds what is being written.
    #[must_use]
    pub fn body(&self) -> Option<&'a Body> {
        self.body
    }
    /// Writes `%name`.
    pub fn value(&mut self, value: ValueId) {
        self.value_part(value, true);
    }
    /// Writes values with a comma between them.
    pub fn values(&mut self, values: impl IntoIterator<Item = ValueId>) {
        self.list(values, |p, value| p.value(value));
    }
    /// Gives arguments of an isolated region the names of values outside.
    pub fn shadow(&mut self, args: &[ValueId], values: impl IntoIterator<Item = ValueId>) {
        let Some(body) = self.body else { return };
        for (&arg, value) in args.iter().zip(values) {
            let name = self.text_of(|p| p.value(value));
            if let Some(name) = name.strip_prefix('%') {
                self.names.give(body, Named::Value(arg), name);
            }
        }
    }
    /// Whether a value counts as none at all.
    fn is_nothing(&self, body: &Body, value: ValueId) -> bool {
        let is_stand_in = |name| body.maker(value).is_some_and(|op| body.name(op) == name);
        self.stand_in.is_some_and(is_stand_in)
    }
    /// Asks for the name of something that has none yet, if something else gives the names.
    fn ask_name(&mut self, body: &Body, about: Named) {
        if let Some(give) = self.given.as_mut().filter(|_| !self.names.has(body, about)) {
            self.names.give(body, about, &give(body, about));
        }
    }
    fn value_part(&mut self, value: ValueId, with_number: bool) {
        if self.collector.is_some() {
            return;
        }
        let Some(body) = self.body else { return };
        self.ask_name(body, Named::Value(value));
        let (head, number) = match self.given {
            Some(_) => (value, None),
            None => self.names.head(body, value),
        };
        match self.names.value(body, head) {
            Some(ValueName::Number(number)) => {
                let _ = write!(self.out, "%{number}");
            }
            Some(ValueName::Text(name)) => {
                let _ = write!(self.out, "%{name}");
            }
            None if self.is_nothing(body, head) => self.text("<<NULL VALUE>>"),
            None => self.text("<<UNKNOWN SSA VALUE>>"),
        }
        if let Some(number) = number.filter(|_| with_number) {
            self.show(format_args!("#{number}"));
        }
    }
    /// Writes `^name`.
    pub fn block_name(&mut self, block: BlockId) {
        let Some(body) = self.body else { return };
        self.ask_name(body, Named::Block(block));
        // Not all of `self` may be borrowed while the name is, so this writes to `out` itself.
        let _ = match self.names.block(body, block) {
            Some((_, Some(name))) => write!(self.out, "^{name}"),
            Some((number, None)) => write!(self.out, "^bb{number}"),
            None => write!(self.out, "INVALIDBLOCK"),
        };
    }
    /// Writes `^name(%a : i32)`: a block to jump to and what it gets.
    pub fn jump(&mut self, block: BlockId, values: &[ValueId]) {
        let Some(body) = self.body else { return };
        self.block_name(block);
        if values.is_empty() {
            return;
        }
        self.text("(");
        self.values(values.iter().copied());
        self.text(" : ");
        self.types(values.iter().map(|&value| body.type_of(value)));
        self.text(")");
    }
    /// Writes an operation of the body: its results, the operation itself, and where it came from.
    pub fn nested_op(&mut self, id: OpId) {
        let Some(body) = self.body else { return };
        if self.is_collecting() { self.collect_op(body.op(id)) } else { self.full_op(body, id) }
    }
    fn full_op(&mut self, body: &'a Body, id: OpId) {
        let around = self.body.replace(body);
        self.result_names(body, id);
        let op = body.op(id);
        self.body = Some(op.body);
        self.op(op);
        self.body = Some(body);
        self.trailing_loc(op.loc(), true);
        if self.options.value_users {
            self.op_users(body, id);
        }
        self.body = around;
    }
    /// Writes `%a, %b:2 = `.
    fn result_names(&mut self, body: &Body, op: OpId) {
        if body.result_count(op) == 0 {
            return;
        }
        body.results(op).for_each(|value| self.ask_name(body, Named::Value(value)));
        let groups = self.names.groups(body, op);
        self.list(groups, |p, (head, count)| {
            p.value_part(head, false);
            if count > 1 {
                p.show(format_args!(":{count}"));
            }
        });
        self.text(" = ");
    }
    /// Whether an operation is written in the generic form, by choice or because it is wrong.
    fn is_generic(&self, op: OpRef<'_>) -> bool {
        let is_foreign = op.def(self.cx).is_some_and(|def| def.print_is_foreign);
        let may_be_wrong = self.checks_each && !is_foreign;
        self.options.generic || may_be_wrong && verify_alone(self.cx, op, &[]).is_err()
    }
    fn op(&mut self, op: OpRef<'a>) {
        let is_generic = self.is_generic(op);
        if !is_generic && let Some(print) = op.def(self.cx).and_then(|def| def.print.as_ref()) {
            self.op_name(op);
            print(self, op);
        } else if !is_generic && self.can_format(op) {
            self.op_name(op);
            self.by_format(op);
        } else {
            self.quoted(self.cx.op_name(op.name()));
            self.generic_op(op);
        }
    }
    /// Writes a name without quotes, and without the dialect where that is known.
    fn op_name(&mut self, op: OpRef<'a>) {
        let name = self.cx.op_name(op.name());
        let default = self.default_dialects.last().copied().unwrap_or("");
        let short = name.strip_prefix(default).and_then(|rest| rest.strip_prefix('.'));
        self.text(short.filter(|rest| !rest.contains('.')).unwrap_or(name));
    }
    /// Writes an operation in the generic form, without its name.
    pub fn generic_op(&mut self, op: OpRef<'a>) {
        self.text("(");
        self.values(op.operands());
        self.text(")");
        if !op.successors().is_empty() {
            self.text("[");
            self.list(op.successors(), |p, &block| p.block_name(block));
            self.text("]");
        }
        let as_attributes = self.options.properties_as_attributes;
        let properties = op.body.properties(op.id);
        if let Some(properties) = properties.filter(|_| !as_attributes) {
            self.text(" <");
            self.attr(properties);
            self.text(">");
        }
        if !op.regions().is_empty() {
            self.text(" (");
            self.list(op.regions(), |p, &region| p.region(region, true, true, true));
            self.text(")");
        }
        let mut attrs = self.cx.entries(op.body.attrs(op.id)).to_vec();
        if let Some(properties) = properties.filter(|_| as_attributes) {
            attrs.extend(self.cx.entries(properties));
        }
        self.optional_dict(&attrs, false, &[]);
        self.text(" : (");
        self.list(op.operands(), |p, value| match p.is_nothing(op.body, value) {
            true => p.text("<<NULL TYPE>>"),
            false => p.ty(op.body.type_of(value)),
        });
        self.text(") -> ");
        self.results(op.result_types());
    }
    /// Writes `%a: i32 {x.y}`, the argument of a region where the text names it before the region.
    pub fn argument(&mut self, arg: ValueId, attrs: &[(Str, Attr)]) {
        let Some(body) = self.body else { return };
        self.value(arg);
        self.text(": ");
        self.ty(body.type_of(arg));
        self.optional_dict(attrs, false, &[]);
        let loc = body.home(arg).map(|block| body.arg_loc(block, body.index(arg)));
        self.trailing_loc(loc.unwrap_or(Loc::UNKNOWN), false);
    }
    /// Writes a region. The entry block's arguments, the last operation of the entry block, and the
    /// name of an entry block without operations can be left out.
    pub fn region(
        &mut self,
        region: RegionId,
        entry_args: bool,
        terminators: bool,
        name_empty_entry: bool,
    ) {
        let Some(body) = self.body else { return };
        if self.collector.is_some() {
            if !self.options.skip_regions {
                self.collect_region(body, region, entry_args);
            }
            return;
        }
        if self.options.skip_regions {
            self.text("{...}");
            return;
        }
        self.text("{\n");
        let owner = body.owner(region).map(|id| OpRef { body, id });
        let owner =
            owner.filter(|op| op.def(self.cx).is_some_and(|def| def.has(Trait::DefaultDialect)));
        let dialect = owner.and_then(|op| self.cx.op_name(op.name()).split('.').next());
        self.default_dialects.push(dialect.unwrap_or(""));
        let predecessors = body.predecessors(region);
        for (index, block) in body.region_blocks(region).enumerate() {
            let is_entry = index == 0;
            let named = (name_empty_entry && body.first_op(block).is_none())
                || (entry_args && !body.args(block).is_empty());
            if !is_entry || named {
                let before = predecessors.get(&block).map_or(&[][..], |all| all);
                self.block_head(body, block, is_entry, before);
            }
            self.block_ops(body, block, terminators || !is_entry);
        }
        self.default_dialects.pop();
        self.spaces();
        self.text("}");
    }
    /// Writes a block of the body, without the braces of its region. Its name with its arguments, and
    /// its terminator, can be left out.
    pub fn block(&mut self, block: BlockId, head: bool, terminator: bool) {
        let Some(body) = self.body else { return };
        let region = body.region_of(block);
        let is_entry = region.and_then(|region| body.entry(region)) == Some(block);
        if self.is_collecting() {
            return self.collect_block(body, block, head);
        }
        if head {
            let mut predecessors = region.map(|region| body.predecessors(region));
            let before = predecessors.as_mut().and_then(|all| all.remove(&block));
            self.block_head(body, block, is_entry, &before.unwrap_or_default());
        }
        self.block_ops(body, block, terminator);
    }
    fn block_head(&mut self, body: &'a Body, block: BlockId, is_entry: bool, before: &[BlockId]) {
        self.spaces();
        self.block_name(block);
        if !body.args(block).is_empty() {
            self.text("(");
            self.list(body.args(block).iter().enumerate(), |p, (index, &arg)| {
                p.value(arg);
                p.text(": ");
                p.ty(body.type_of(arg));
                p.trailing_loc(body.arg_loc(block, index), false);
            });
            self.text(")");
        }
        self.text(":");
        match before {
            [] if is_entry => {}
            [] => self.text("  // no predecessors"),
            [one] => {
                self.text("  // pred: ");
                self.block_name(*one);
            }
            several => {
                self.show(format_args!("  // {} preds: ", several.len()));
                let mut sorted = several.to_vec();
                sorted.sort_by_key(|&block| self.names.block(body, block).map(|name| name.0));
                self.list(sorted, Self::block_name);
            }
        }
        self.new_line();
    }
    fn block_ops(&mut self, body: &'a Body, block: BlockId, terminator: bool) {
        self.indent += 2;
        if self.options.value_users {
            for &arg in body.args(block) {
                self.spaces();
                self.arg_users(body, arg);
            }
        }
        for op in body.block_ops(block) {
            let ends = |op| {
                let def = body.op(op).def(self.cx);
                def.is_some_and(|def| def.has(Trait::Terminator))
            };
            if !terminator && body.next(op).is_none() && ends(op) {
                break;
            }
            self.spaces();
            self.full_op(body, op);
            self.new_line();
        }
        self.indent -= 2;
    }

    // ---- Comments about users -------------------------------------------------------------------

    fn op_users(&mut self, body: &Body, op: OpId) {
        let count = body.result_count(op);
        if count == 0 {
            if body.operand_count(op) > 0 {
                self.text(" // id: ");
                self.op_number(body, op);
            }
            return;
        }
        if body.all_unused(op) {
            self.text(" // unused");
            return;
        }
        let mut users: Vec<_> =
            body.results(op).flat_map(|value| body.uses(value)).map(|(user, _)| user).collect();
        users.sort_unstable();
        users.dedup();
        let results: usize = users.iter().map(|&user| body.result_count(user)).sum();
        let one = results <= 1 && users.len() <= 1 && count == 1;
        self.text(if one { " // user: " } else { " // users: " });
        self.list(body.results(op), |p, value| {
            let (open, close) = if count > 1 { ("(", ")") } else { ("", "") };
            p.text(open);
            p.users(body, value);
            p.text(close);
        });
    }
    fn arg_users(&mut self, body: &Body, arg: ValueId) {
        self.text("// ");
        self.value(arg);
        if body.is_unused(arg) {
            self.text(" is unused");
        } else {
            self.text(" is used by ");
            self.users(body, arg);
        }
        self.new_line();
    }
    fn users(&mut self, body: &Body, value: ValueId) {
        if body.is_unused(value) {
            self.text("unused");
        }
        let mut seen = Vec::new();
        for (user, _) in body.uses(value) {
            if seen.contains(&user) {
                continue;
            }
            if !seen.is_empty() {
                self.text(", ");
            }
            seen.push(user);
            if body.result_count(user) == 0 {
                self.op_number(body, user);
            } else {
                self.values(body.results(user));
            }
        }
    }
    fn op_number(&mut self, body: &Body, op: OpId) {
        match self.names.op(body, op) {
            Some(number) => self.show(format_args!("%{number}")),
            None => self.text("<<UNKNOWN OPERATION>>"),
        }
    }
}

/// How many elements a type with a known shape has.
pub(super) fn element_count(cx: &Context, ty: Type) -> usize {
    count(cx.shape(ty).unwrap_or(&[]))
}

/// The declaration of a type or attribute of a dialect, with what it holds.
fn declared(cx: &Context, item: Item) -> Option<((&Dialect, &ParamDef), &Params)> {
    match item {
        Item::Attr(attr) => match cx.attr_data(attr) {
            AttrData::Dialect { definition, params } => Some((cx.attr_def(*definition), params)),
            _ => None,
        },
        Item::Type(ty) => match cx.type_data(ty) {
            TypeData::Dialect { definition, params } => Some((cx.type_def(*definition), params)),
            _ => None,
        },
    }
}

fn count(shape: &[i64]) -> usize {
    let sizes = shape.iter().map(|&size| usize::try_from(size).unwrap_or(0));
    // A size of zero makes the whole empty, however large the others are.
    if shape.contains(&0) { 0 } else { sizes.fold(1, usize::saturating_mul) }
}

/// The type of the numbers that a `dense` attribute keeps for elements that aren't numbers.
pub(super) fn stored_as(cx: &Context, element: Type) -> Option<Type> {
    let TypeData::Dialect { definition, .. } = cx.type_data(element) else { return None };
    cx.type_def(*definition).1.elements_as
}

/// How many bytes an element takes in a `dense` attribute, if the type can be in one.
pub(super) fn element_size(cx: &Context, element: Type) -> Option<usize> {
    let element = stored_as(cx, element).unwrap_or(element);
    if let TypeData::Complex(part) = cx.type_data(element) {
        return Some(element_size(cx, *part)? * 2);
    }
    cx.width(element).map(|width| width.div_ceil(8) as usize)
}
