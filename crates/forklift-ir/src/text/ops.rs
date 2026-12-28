//! Reads operations, regions and whole files.
//!
//! The grammar and the messages are those of `OperationParser` and `TopLevelOperationParser` in
//! `mlir/lib/AsmParser/Parser.cpp` of LLVM 23.1.4.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use super::lex::{Kind, string_value};
use super::read::{Brackets, Reader, u64_value};
use crate::body::{BlockId, Body, OpId, OpState, Place, RegionId, Shift, ValueId};
use crate::context::Context;
use crate::data::{Attr, AttrData, Location, OpName, Signature, Str, Type, TypeData};
use crate::declare::{AttrSlot, Shape};
use crate::dialect::{OpDef, Trait};
use crate::location::{Checked, Diagnostic, Loc};

/// The name of a value that is used, before the value is known.
#[derive(Clone, Copy, Debug)]
pub struct Operand<'a> {
    name: &'a str,
    /// Which of the results that share the name.
    number: u32,
    at: usize,
}

impl Operand<'_> {
    /// Another of the results that share the name.
    #[must_use]
    pub fn with_number(self, number: u32) -> Self {
        Self { number, ..self }
    }
}

/// An argument of a region that the text names before the region: `%a: i32 {x.y} loc(...)`.
#[derive(Clone, Debug)]
pub struct Argument<'a> {
    /// The name, if it has one.
    pub name: Option<Operand<'a>>,
    /// The type. Without one in the text, `none` stands here until it is known.
    pub ty: Type,
    /// The attributes.
    pub attrs: Vec<(Str, Attr)>,
    loc: Option<Loc>,
}

impl<'a> Argument<'a> {
    /// An argument whose name was read before its type.
    #[must_use]
    pub fn new(name: Operand<'a>, ty: Type, loc: Option<Loc>) -> Self {
        Self { name: Some(name), ty, attrs: Vec::new(), loc }
    }
}

/// What has been read of an operation.
#[derive(Default)]
pub struct ParsedOp {
    /// The operands.
    pub operands: SmallVec<[ValueId; 4]>,
    /// The types of the results.
    pub results: SmallVec<[Type; 2]>,
    /// The blocks that it can jump to.
    pub successors: SmallVec<[BlockId; 2]>,
    /// The regions.
    pub regions: SmallVec<[RegionId; 2]>,
    /// The attributes, whether the operation's declaration names them or not.
    pub attrs: Vec<(Str, Attr)>,
    /// The properties that the operation's own syntax gives. An attribute can have the same name.
    pub own: Vec<(Str, Attr)>,
    /// Where the operation is, if its own syntax says so and no location comes after it.
    pub loc: Option<Loc>,
    /// What stood in `<...>`.
    properties: Option<Attr>,
}

impl ParsedOp {
    /// An attribute that was read, by its name.
    #[must_use]
    pub fn attr(&self, cx: &Context, name: &str) -> Option<Attr> {
        self.attrs.iter().rfind(|entry| cx.text(entry.0) == name).map(|entry| entry.1)
    }
    /// Sets what is there or not and has no other value.
    pub(super) fn set_unit(&mut self, cx: &Context, slot: &AttrSlot) {
        let is_property = slot.constraint.property.is_some();
        let into = if is_property { &mut self.own } else { &mut self.attrs };
        into.push((cx.str(&slot.name), Attr::UNIT));
    }
}

/// Where a name stands for a value.
#[derive(Clone, Copy)]
struct Definition {
    value: ValueId,
    /// Which body the value is in.
    body: u32,
    at: usize,
    /// Set if the value stands in for one that comes later: the operation that uses it.
    awaited_by: Option<(OpName, Loc)>,
}

/// The names of an operation whose names don't mix with those around it.
#[derive(Default)]
struct IsolatedNames<'a> {
    values: FxHashMap<(&'a str, u32), Definition>,
    /// What each open region defines.
    regions: Vec<Vec<(&'a str, u32)>>,
}

/// The names of a region's blocks.
#[derive(Default)]
struct BlockNames<'a> {
    names: FxHashMap<&'a str, BlockId>,
    /// The blocks that were named but not yet defined, and where.
    awaited: FxHashMap<BlockId, usize>,
}

/// A body that is being filled.
struct OpenBody {
    /// Bodies are numbered in the order in which they begin.
    number: u32,
    body: Body,
    /// What stood in for values that are defined by now. An operation is made after its regions, so if
    /// one of them defines a value that the operation itself uses, the stand-in is still needed.
    replaced: Vec<OpId>,
}

impl OpenBody {
    fn new(number: u32, body: Body) -> Self {
        Self { number, body, replaced: Vec::new() }
    }
    /// Erases the stand-ins that nothing needed after all.
    fn drop_replaced(&mut self) {
        for op in self.replaced.drain(..) {
            if self.body.all_unused(op) {
                self.body.erase(op);
            }
        }
    }
}

/// The names before an operation, and how many results each stands for.
type GivenNames<'a> = SmallVec<[(Operand<'a>, u64); 1]>;

/// How much was half read at some moment: see [`OpReader::mark`].
pub struct Mark<'a> {
    bodies: usize,
    names: usize,
    regions: usize,
    blocks: usize,
    dialects: usize,
    own_syntax_of: Option<&'a str>,
    current: Option<(OpName, Loc)>,
    given: GivenNames<'a>,
}

/// Reads operations. A dialect's own syntax for them is read through it too.
pub struct OpReader<'a> {
    /// Reads all that isn't about operations.
    pub text: Reader<'a>,
    /// The bodies that are being filled, the innermost last.
    bodies: Vec<OpenBody>,
    body_count: u32,
    /// The block of the module around all that is read.
    top: BlockId,
    names: Vec<IsolatedNames<'a>>,
    blocks: Vec<BlockNames<'a>>,
    /// Where values are used that nothing has defined yet.
    awaited: BTreeSet<usize>,
    /// The aliases of locations that weren't known where they were used.
    late_locs: Vec<(usize, &'a str)>,
    default_dialects: Vec<&'a str>,
    /// The operation that is being read.
    current: Option<(OpName, Loc)>,
    /// The names that the text gives to its results.
    given: GivenNames<'a>,
    /// Says which part of its name a value, or with `true` a block, keeps. As in MLIR, names are
    /// forgotten if this isn't set.
    pub keep_name: Option<fn(&str, bool) -> &str>,
}

/// Reads a file, or a part of one. The source was given to the context with
/// [`Context::add_source`]. The result is a module, whose text may leave out the module itself.
///
/// # Errors
/// What is wrong with the text. The module isn't checked beyond that.
pub fn parse(cx: &Context, source: u32, part: Range<usize>) -> Result<Body, Vec<Diagnostic>> {
    check_size(cx, source)?;
    OpReader::new(cx, source, part).module()
}

/// Reads a file as [`parse`] does, but always puts a module around what is in it.
///
/// # Errors
/// What is wrong with the text.
pub fn parse_file(cx: &Context, source: u32, part: Range<usize>) -> Result<Body, Vec<Diagnostic>> {
    check_size(cx, source)?;
    OpReader::new(cx, source, part).file()
}

fn check_size(cx: &Context, source: u32) -> Result<(), Vec<Diagnostic>> {
    if u32::try_from(cx.source(source).text.len()).is_ok() {
        return Ok(());
    }
    let message = "a source of 4 GB or more isn't supported";
    Err(vec![*Diagnostic::error(Loc::UNKNOWN, message)])
}

impl<'a> OpReader<'a> {
    /// Begins to read a source, or a part of one. What it holds goes to a module.
    #[must_use]
    pub fn new(cx: &'a Context, source: u32, part: Range<usize>) -> Self {
        let name = cx.str(&cx.source(source).name);
        let file = Location::File { name, start: (0, 0), end: (0, 0) };
        let loc = Loc::attribute(cx.attr(AttrData::Location(file)));
        let module = cx.name("builtin.module");
        let mut body = Body::new(module, loc, 0);
        let region = body.new_region();
        let top = body.append_block(region);
        body.finish_root(OpState::new(module, loc).region(region));
        let mut reader = Self {
            text: Reader::new(cx, source, part),
            bodies: vec![OpenBody::new(0, body)],
            body_count: 0,
            top,
            names: Vec::new(),
            blocks: Vec::new(),
            awaited: BTreeSet::new(),
            late_locs: Vec::new(),
            default_dialects: vec!["builtin"],
            current: None,
            given: GivenNames::new(),
            keep_name: None,
        };
        reader.open_scope(true);
        reader
    }
    /// How much is half read now.
    #[must_use]
    pub fn mark(&self) -> Mark<'a> {
        Mark {
            bodies: self.bodies.len(),
            names: self.names.len(),
            regions: self.names.last().map_or(0, |names| names.regions.len()),
            blocks: self.blocks.len(),
            dialects: self.default_dialects.len(),
            own_syntax_of: self.text.own_syntax_of,
            current: self.current,
            given: self.given.clone(),
        }
    }
    /// Goes back to where only so much was half read, after an error.
    pub fn give_up(&mut self, to: Mark<'a>) {
        self.bodies.truncate(to.bodies);
        self.names.truncate(to.names);
        self.names().regions.truncate(to.regions);
        self.blocks.truncate(to.blocks);
        self.default_dialects.truncate(to.dialects);
        self.text.own_syntax_of = to.own_syntax_of;
        self.current = to.current;
        self.given = to.given;
    }
    fn cx(&self) -> &'a Context {
        self.text.cx
    }
    /// The body that operations go to.
    pub fn body(&mut self) -> &mut Body {
        &mut self.innermost().body
    }
    fn body_number(&self) -> u32 {
        self.bodies.last().map_or(0, |open| open.number)
    }
    fn open_body(&mut self, name: OpName, loc: Loc) {
        self.body_count += 1;
        self.bodies.push(OpenBody::new(self.body_count, Body::new(name, loc, 0)));
    }
    fn close_body(&mut self) -> Body {
        self.innermost().drop_replaced();
        self.bodies.pop().expect("a body that was opened").body
    }
    fn innermost(&mut self) -> &mut OpenBody {
        self.bodies.last_mut().expect("a reader has a body")
    }

    // ---- Files ----------------------------------------------------------------------------------

    /// Reads all that is left. The result is a module, whose text may leave out the module itself.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn module(self) -> Result<Body, Vec<Diagnostic>> {
        let mut file = self.file()?;
        // A file with one module is that module.
        let block = file.entry(file.regions(file.root())[0]);
        if let Some(only) = block.and_then(|block| file.first_op(block))
            && file.next(only).is_none()
            && file.name(only) == file.name(file.root())
            && let Some(child) = file.take_child(only)
        {
            return Ok(Arc::unwrap_or_clone(child));
        }
        Ok(file)
    }
    fn file(mut self) -> Result<Body, Vec<Diagnostic>> {
        while self.text.token.kind != Kind::End {
            let result = match self.text.token.kind {
                Kind::Hash => self.attr_alias(),
                Kind::Exclamation => self.type_alias(),
                Kind::Mark("{-#") => {
                    self.text.fail("dialect resources in a file aren't supported yet")
                }
                _ => self.op_at_end(self.top),
            };
            result.map_err(|error| vec![*error])?;
        }
        if !self.awaited.is_empty() {
            let message = "use of undeclared SSA value name";
            let errors = self.awaited.iter().map(|&at| *self.text.error_at(at, message));
            return Err(errors.collect());
        }
        self.resolve_late_locs().map_err(|error| vec![*error])?;
        self.close_scope()?;
        Ok(self.close_body())
    }
    /// Reads one operation, which is in no block then. Its results keep their names for those that
    /// are read later.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn next_op(&mut self) -> Checked<OpId> {
        self.op_at_end(self.top)?;
        self.innermost().drop_replaced();
        let top = self.top;
        let body = self.body();
        let op = body.last_op(top).expect("the operation just read");
        body.detach(op);
        Ok(op)
    }
    /// Follows what was read when it has become part of another body.
    pub fn follow(&mut self, by: Shift) {
        self.top = by.block(self.top);
        for names in &mut self.names {
            names.values.values_mut().for_each(|found| found.value = by.value(found.value));
        }
        for blocks in &mut self.blocks {
            blocks.names.values_mut().for_each(|block| *block = by.block(*block));
            let awaited = std::mem::take(&mut blocks.awaited);
            blocks.awaited = awaited.into_iter().map(|(block, at)| (by.block(block), at)).collect();
        }
    }
    fn attr_alias(&mut self) -> Checked {
        let name = &self.text.spelling()[1..];
        if self.text.attr_aliases.contains_key(name) {
            return self.text.fail(format!("redefinition of attribute alias id '{name}'"));
        }
        if name.contains('.') {
            let message = "attribute names with a '.' are reserved for dialect-defined names";
            return self.text.fail(message);
        }
        self.text.advance();
        self.text.expect("=", "expected '=' in attribute alias definition")?;
        let value = self.text.alias_value(Reader::attr)?;
        self.text.attr_aliases.insert(name, value);
        Ok(())
    }
    fn type_alias(&mut self) -> Checked {
        let name = &self.text.spelling()[1..];
        if self.text.type_aliases.contains_key(name) {
            return self.text.fail(format!("redefinition of type alias id '{name}'"));
        }
        if name.contains('.') {
            let message = "type names with a '.' are reserved for dialect-defined names";
            return self.text.fail(message);
        }
        self.text.advance();
        self.text.expect("=", "expected '=' in type alias definition")?;
        let value = self.text.alias_value(Reader::ty)?;
        self.text.type_aliases.insert(name, value);
        Ok(())
    }
    fn resolve_late_locs(&mut self) -> Checked {
        if self.late_locs.is_empty() {
            return Ok(());
        }
        let mut locs = Vec::new();
        for &(at, name) in &self.late_locs {
            let Some(&(attr, _)) = self.text.attr_aliases.get(name) else {
                return self.text.fail_at(at, "operation location alias was never defined");
            };
            locs.push(self.as_loc(at, attr)?);
        }
        self.body().update_locs(&|loc| loc.late().map_or(loc, |at| locs[at]));
        Ok(())
    }

    // ---- Names ----------------------------------------------------------------------------------

    fn open_scope(&mut self, isolated: bool) {
        self.blocks.push(BlockNames::default());
        if isolated {
            self.names.push(IsolatedNames::default());
        }
        self.names().regions.push(Vec::new());
    }
    fn close_scope(&mut self) -> Result<(), Vec<Diagnostic>> {
        let blocks = self.blocks.pop().unwrap_or_default();
        if !blocks.awaited.is_empty() {
            let mut places: Vec<_> = blocks.awaited.into_values().collect();
            places.sort_unstable();
            let message = "reference to an undefined block";
            return Err(places.iter().map(|&at| *self.text.error_at(at, message)).collect());
        }
        let names = self.names();
        for name in names.regions.pop().unwrap_or_default() {
            names.values.remove(&name);
        }
        if names.regions.is_empty() {
            self.names.pop();
        }
        Ok(())
    }
    fn names(&mut self) -> &mut IsolatedNames<'a> {
        self.names.last_mut().expect("a scope that is open")
    }
    fn name_to_keep(&self, name: &str, is_block: bool) -> Option<Str> {
        let kept = self.keep_name?(&name[1..], is_block);
        (!kept.is_empty()).then(|| self.cx().str(kept))
    }
    /// Gives a name to a value.
    ///
    /// # Errors
    /// If another value has the name, or if it was used for a value of another type.
    pub fn define(&mut self, name: Operand<'a>, value: ValueId) -> Checked {
        let key = (name.name, name.number);
        if let Some(&before) = self.names().values.get(&key) {
            self.replace_stand_in(name, before, value)?;
        }
        let body = self.body_number();
        let definition = Definition { value, body, at: name.at, awaited_by: None };
        let names = self.names();
        names.values.insert(key, definition);
        if let Some(region) = names.regions.last_mut() {
            region.push(key);
        }
        if let Some(kept) = self.name_to_keep(name.name, false) {
            self.body().set_value_name(value, Some(kept));
        }
        Ok(())
    }
    /// Puts a value where another stood in for it.
    fn replace_stand_in(
        &mut self,
        name: Operand<'a>,
        before: Definition,
        value: ValueId,
    ) -> Checked {
        let Some(user) = before.awaited_by else {
            let message = format!("redefinition of SSA value '{}'", name.name);
            let error = self.text.error_at(name.at, message);
            return Err(error.note(self.text.loc_at(before.at), "previously defined here"));
        };
        if before.body != self.body_number() {
            return Err(self.not_isolated(user));
        }
        let (old, new) = (self.body().type_of(before.value), self.body().type_of(value));
        if old != new {
            let new = self.cx().quoted(new);
            let message =
                format!("definition of SSA value '{}#{}' has type {new}", name.name, name.number);
            let note = format!("previously used here with type {}", self.cx().quoted(old));
            let error = self.text.error_at(name.at, message);
            return Err(error.note(self.text.loc_at(before.at), note));
        }
        let open = self.innermost();
        open.body.replace_uses(before.value, value);
        open.replaced.extend(open.body.maker(before.value));
        self.awaited.remove(&before.at);
        Ok(())
    }
    /// Reads `%name` or `%name#1`.
    pub fn operand(&mut self) -> Checked<Operand<'a>> {
        let at = self.text.token.start;
        let name = self.text.expect_kind(Kind::Percent, "expected SSA operand")?;
        let mut number = 0;
        if self.text.token.kind == Kind::Hash {
            let Ok(given) = self.text.spelling()[1..].parse() else {
                return self.text.fail("invalid SSA value result number");
            };
            number = given;
            self.text.advance();
        }
        Ok(Operand { name, number, at })
    }
    /// Reads the operand at a place that was gone past before.
    pub fn operand_at(&mut self, at: usize) -> Checked<Operand<'a>> {
        let here = self.text.place();
        self.text.go_to(at);
        let operand = self.operand()?;
        self.text.go_to(here);
        Ok(operand)
    }
    /// Reads operands with commas between them, if there are any.
    pub fn operands(&mut self) -> Checked<Vec<Operand<'a>>> {
        let mut operands = Vec::new();
        if self.text.token.kind != Kind::Percent {
            return Ok(operands);
        }
        operands.push(self.operand()?);
        while self.text.accept(",") {
            operands.push(self.operand()?);
        }
        Ok(operands)
    }
    /// Reads as many operands as there have to be, with commas between them.
    pub fn operands_exactly(&mut self, count: usize) -> Checked<Vec<Operand<'a>>> {
        let at = self.text.place();
        if self.text.sees("(") || self.text.sees("[") {
            return self.text.fail("unexpected delimiter");
        }
        if !self.sees_value() {
            return self.text.wrong_token("expected operand");
        }
        let operands = self.operands()?;
        if operands.len() == count {
            return Ok(operands);
        }
        self.text.refuse_at(at, format!("expected {count} operands"))
    }
    /// Finds the value that a name stands for. A value that is defined later gets a stand-in.
    pub fn resolve(&mut self, operand: Operand<'a>, ty: Type) -> Checked<ValueId> {
        let key = (operand.name, operand.number);
        if let Some(&found) = self.names().values.get(&key) {
            return self.check_use(operand, found, ty);
        }
        let first = self.names().values.get(&(operand.name, 0));
        if first.is_some_and(|first| first.awaited_by.is_none()) {
            return self.text.fail_at(operand.at, "reference to invalid result number");
        }
        let loc = self.text.loc_at(operand.at);
        let stand_in = OpState::new(self.cx().name(STAND_IN), loc).results(&[ty]);
        let body = self.body();
        let op = body.create(stand_in);
        let value = body.result(op, 0);
        let awaited_by = Some(self.user(operand));
        let definition = Definition { value, body: self.body_number(), at: operand.at, awaited_by };
        self.names().values.insert(key, definition);
        self.awaited.insert(operand.at);
        Ok(value)
    }
    /// Where the operation that is being read begins.
    #[must_use]
    pub fn op_loc(&self) -> Loc {
        self.current.map_or(Loc::UNKNOWN, |current| current.1)
    }
    /// An error about the whole operation whose own syntax is being read.
    #[must_use]
    pub fn refuse_op(&self, message: &str) -> Box<Diagnostic> {
        Diagnostic::error(self.op_loc(), self.text.with_op(message.to_owned()))
    }
    /// The operation that an operand is for.
    fn user(&self, operand: Operand<'a>) -> (OpName, Loc) {
        let module = || (self.cx().name("builtin.module"), self.text.loc_at(operand.at));
        self.current.unwrap_or_else(module)
    }
    /// Checks that a value has the type and is in the body that a use needs.
    fn check_use(&self, operand: Operand<'a>, found: Definition, ty: Type) -> Checked<ValueId> {
        let open = self.bodies.iter().find(|open| open.number == found.body);
        let got = open.map(|open| open.body.type_of(found.value));
        if let Some(got) = got.filter(|&got| got != ty) {
            let (want, got) = (self.cx().quoted(ty), self.cx().quoted(got));
            let message = format!(
                "use of value '{}' expects different type than prior uses: {want} vs {got}",
                operand.name
            );
            let error = self.text.error_at(operand.at, message);
            return Err(error.note(self.text.loc_at(found.at), "prior use here"));
        }
        if found.body != self.body_number() {
            return Err(self.not_isolated(self.user(operand)));
        }
        Ok(found.value)
    }
    /// Finds the values that names stand for, one type for each. The location is for the error that
    /// there are more or fewer types.
    pub fn resolve_all(
        &mut self,
        operands: &[Operand<'a>],
        types: &[Type],
        at: Loc,
        into: &mut ParsedOp,
    ) -> Checked {
        if operands.len() != types.len() {
            let (got, types) = (operands.len(), types.len());
            let message = format!(
                "number of operands and types do not match: got {got} operands and {types} types"
            );
            return Err(Diagnostic::error(at, self.text.with_op(message)));
        }
        for (&operand, &ty) in operands.iter().zip(types) {
            into.operands.push(self.resolve(operand, ty)?);
        }
        Ok(())
    }
    fn not_isolated(&self, (name, loc): (OpName, Loc)) -> Box<Diagnostic> {
        let name = self.cx().op_name(name);
        let message = format!("'{name}' op using value defined outside the region");
        let root = |open: &OpenBody| open.body.loc(open.body.root());
        let around = self.bodies.last().map_or(Loc::UNKNOWN, root);
        Diagnostic::error(loc, message).note(around, "required by region isolation constraints")
    }

    // ---- Operations -----------------------------------------------------------------------------

    fn op_at_end(&mut self, block: BlockId) -> Checked {
        let around = self.current;
        let at = self.text.token.start;
        let names = self.names_before_op()?;
        let outer = std::mem::replace(&mut self.given, names);
        let op = match self.text.token.kind {
            Kind::Word | Kind::Keyword => self.custom_op()?,
            Kind::String => self.generic_op()?,
            _ => return self.text.wrong_token("expected operation name in quotes"),
        };
        self.current = around;
        let names = std::mem::replace(&mut self.given, outer);
        self.body().put(op, Place::End(block));
        if names.is_empty() {
            return Ok(());
        }
        self.name_results(op, at, names)
    }
    fn name_results(&mut self, op: OpId, at: usize, names: GivenNames<'a>) -> Checked {
        let count = self.body().result_count(op);
        let given = names.iter().fold(0, |sum: u64, name| sum.saturating_add(name.1));
        if count == 0 {
            return self.text.fail_at(at, "cannot name an operation with no results");
        }
        if given != count as u64 {
            return self.text.fail_at(
                at,
                format!("operation defines {count} results but was provided {given} to bind"),
            );
        }
        let mut results = self.body().results(op);
        for (name, count) in names {
            for (number, value) in
                (0..).zip(results.by_ref().take(usize::try_from(count).unwrap_or(0)))
            {
                self.define(Operand { number, ..name }, value)?;
            }
        }
        Ok(())
    }
    /// Reads `%a, %b:2 =`, if it is there.
    fn names_before_op(&mut self) -> Checked<GivenNames<'a>> {
        let mut names = GivenNames::new();
        if self.text.token.kind != Kind::Percent {
            return Ok(names);
        }
        self.text.list(|r| {
            let at = r.token.start;
            let name = r.expect_kind(Kind::Percent, "expected valid ssa identifier")?;
            let count = r.result_count()?;
            names.push((Operand { name, number: 0, at }, count));
            Ok(())
        })?;
        self.text.expect("=", "expected '=' after SSA name")?;
        Ok(names)
    }
    fn generic_op(&mut self) -> Checked<OpId> {
        let loc = self.text.loc_at(self.text.token.start);
        let name = self.generic_name()?;
        self.current = Some((name, loc));
        let mut op = ParsedOp::default();
        self.text.expect("(", "expected '(' to start operand list")?;
        let operands = self.operands()?;
        self.text.expect(")", "expected ')' to end operand list")?;
        self.generic_rest(name, loc, &operands, &mut op)?;
        self.finish_op(name, loc, op)
    }
    /// Reads what comes after the operands in the generic form.
    fn generic_rest(
        &mut self,
        name: OpName,
        loc: Loc,
        operands: &[Operand<'a>],
        op: &mut ParsedOp,
    ) -> Checked {
        let def = self.cx().op_def(name);
        if self.text.sees("[") {
            // Without a shape, the declaration doesn't say what the operation can have.
            if def.is_some_and(|def| def.shape.is_some() && !def.has(Trait::Terminator)) {
                return self.text.fail("successors in non-terminator");
            }
            self.successors(op)?;
        }
        if self.text.accept("<") {
            op.properties = Some(self.text.attr()?);
            self.text.expect(">", "expected '>' to close properties")?;
        }
        if def.is_some_and(OpDef::owns_body) {
            self.open_body(name, loc);
        }
        self.generic_regions(op)?;
        self.current = Some((name, loc));
        if self.text.sees("{") {
            op.attrs = self.text.dict()?;
        }
        self.text.expect(":", "expected ':' followed by operation type")?;
        self.generic_types(operands, op)?;
        if op.properties.is_none() { self.check_attrs(name, loc, op) } else { Ok(()) }
    }
    /// Checks attributes that the operation's declaration knows. In `<{...}>` they are checked when
    /// they become properties.
    fn check_attrs(&self, name: OpName, loc: Loc, op: &ParsedOp) -> Checked {
        let cx = self.cx();
        let Some(shape) = cx.op_def(name).and_then(|def| def.shape.as_ref()) else { return Ok(()) };
        let attr = |slot: &AttrSlot| {
            op.attr(cx, &slot.name).filter(|_| slot.constraint.property.is_none())
        };
        match shape.wrong_attr(cx, &attr, cx.op_dialect(name)) {
            Some(message) => {
                Err(Diagnostic::error(loc, format!("'{}' op {message}", cx.op_name(name))))
            }
            None => Ok(()),
        }
    }
    fn generic_name(&mut self) -> Checked<OpName> {
        let spelled = string_value(self.text.spelling());
        if spelled.is_empty() {
            return self.text.fail("empty operation name is invalid");
        }
        if spelled.contains('\0') {
            return self.text.fail("null character not allowed in operation name");
        }
        self.text.advance();
        let name = self.cx().name(&spelled);
        if self.cx().op_dialect(name).is_none() && !self.cx().allows_unregistered() {
            return self.text.fail(
                "operation being parsed with an unregistered dialect. If this is intended, please \
                 use -allow-unregistered-dialect with the MLIR tool used",
            );
        }
        Ok(name)
    }
    fn generic_regions(&mut self, op: &mut ParsedOp) -> Checked {
        if !self.text.accept("(") {
            return Ok(());
        }
        op.regions.push(self.region(false)?);
        while self.text.accept(",") {
            op.regions.push(self.region(false)?);
        }
        self.text.expect(")", "expected ')' to end region list")
    }
    fn generic_types(&mut self, operands: &[Operand<'a>], op: &mut ParsedOp) -> Checked {
        let at = self.text.token.start;
        let Ok((inputs, results)) = self.text.signature()? else {
            return self.text.fail_at(at, "expected function type");
        };
        if inputs.len() != operands.len() {
            let plural = if operands.len() == 1 { "" } else { "s" };
            let (want, got) = (operands.len(), inputs.len());
            let message = format!("expected {want} operand type{plural} but had {got}");
            return self.text.fail_at(at, message);
        }
        op.results = results.into();
        self.check_own_body(!operands.is_empty(), !op.results.is_empty())?;
        for (&operand, ty) in operands.iter().zip(inputs) {
            op.operands.push(self.resolve(operand, ty)?);
        }
        Ok(())
    }
    /// An operation with a body of its own has nothing that leads into or out of it.
    fn check_own_body(&self, operands: bool, results: bool) -> Checked {
        let Some((name, loc)) = self.current else { return Ok(()) };
        if !self.cx().op_def(name).is_some_and(OpDef::owns_body) || !operands && !results {
            return Ok(());
        }
        let what = if operands { "operands" } else { "results" };
        let name = self.cx().op_name(name);
        Err(Diagnostic::error(loc, format!("'{name}' op requires zero {what}")))
    }
    fn successors(&mut self, op: &mut ParsedOp) -> Checked {
        self.text.advance();
        if self.text.sees("]") {
            return self.text.wrong_token("expected list element");
        }
        loop {
            let block = self.successor()?;
            op.successors.push(block);
            if !self.text.accept(",") {
                break;
            }
        }
        self.text.expect("]", "expected ',' or ']'")
    }
    /// Reads the name of a block to jump to.
    pub fn successor(&mut self) -> Checked<BlockId> {
        let at = self.text.token.start;
        let name = self.text.expect_kind(Kind::Caret, "expected block name")?;
        if let Some(&block) = self.block_names().names.get(name) {
            return Ok(block);
        }
        let block = self.body().new_block();
        let blocks = self.block_names();
        blocks.names.insert(name, block);
        blocks.awaited.insert(block, at);
        Ok(block)
    }
    /// Reads `^name(%a : i32)`: a block to jump to, and what it gets with the types of that.
    pub fn jump(&mut self) -> Checked<(BlockId, Vec<Operand<'a>>, Vec<Type>)> {
        let block = self.successor()?;
        if !self.text.accept("(") {
            return Ok((block, Vec::new(), Vec::new()));
        }
        let operands = self.operands()?;
        self.text.literal(":")?;
        let types = self.text.types()?;
        self.text.literal(")")?;
        Ok((block, operands, types))
    }
    fn block_names(&mut self) -> &mut BlockNames<'a> {
        self.blocks.last_mut().expect("a scope that is open")
    }
    fn custom_op(&mut self) -> Checked<OpId> {
        let cx = self.cx();
        let at = self.text.token.start;
        let loc = self.text.loc_at(at);
        let (name, def) = self.custom_name()?;
        let full = cx.op_name(name);
        if def.make.is_none() && def.parse.is_none() && def.format.is_none() {
            let message = format!("'{full}' op has no custom assembly form");
            return Err(Diagnostic::error(loc, message));
        }
        self.current = Some((name, loc));
        if let Some(make) = &def.make {
            let op = self.own_syntax(name, def, |reader| make(reader))?;
            return self.finish_made(op, loc);
        }
        if def.owns_body() {
            self.open_body(name, loc);
        }
        let op = self.own_syntax(name, def, |reader| {
            let mut op = ParsedOp::default();
            match &def.parse {
                Some(parse) => parse(reader, &mut op)?,
                None => reader.by_format(name, &mut op, at)?,
            }
            Ok(op)
        })?;
        self.finish_op(name, loc, op)
    }
    /// Reads what follows the name of an operation, as its dialect writes it.
    fn own_syntax<T>(
        &mut self,
        name: OpName,
        def: &OpDef,
        read: impl FnOnce(&mut Self) -> Checked<T>,
    ) -> Checked<T> {
        let full = self.cx().op_name(name);
        let own = full.split('.').next().filter(|_| def.has(Trait::DefaultDialect));
        self.default_dialects.push(own.unwrap_or(""));
        let around = self.text.own_syntax_of.replace(full);
        let op = read(self)?;
        self.text.own_syntax_of = around;
        self.default_dialects.pop();
        Ok(op)
    }
    /// Says where an operation is that its syntax made, unless it knows that already.
    fn finish_made(&mut self, op: OpId, loc: Loc) -> Checked<OpId> {
        let read = self.trailing_loc()?;
        let mut body = self.body();
        if read.is_some() || body.op(op).loc() == Loc::UNKNOWN {
            let mut id = op;
            if body.child(op).is_some() {
                body = body.child_mut(op).expect("it was just seen");
                id = body.root();
            }
            body.set_loc(id, read.unwrap_or(loc));
        }
        Ok(op)
    }
    /// Finds the operation that a name without quotes stands for. The dialect's name can be left
    /// out inside some operations.
    fn custom_name(&mut self) -> Checked<(OpName, &'a OpDef)> {
        let (cx, at, spelled) = (self.cx(), self.text.place(), self.text.spelling());
        let name = self.op_name()?;
        if let Some(def) = cx.op_def(name) {
            return Ok((name, def));
        }
        let full = cx.op_name(name);
        let tried =
            if full == spelled { String::new() } else { format!(" (tried '{full}' as well)") };
        if cx.op_dialect(name).is_some() {
            return self.text.fail_at(at, format!("custom op '{spelled}' is unknown{tried}"));
        }
        Err(self.unknown_dialect(at, full, format!("'{spelled}' {tried}")))
    }
    /// Reads the name of an operation that isn't in quotes. The dialect's name can be left out
    /// inside some operations.
    pub fn op_name(&mut self) -> Checked<OpName> {
        let (cx, spelled) = (self.cx(), self.text.spelling());
        if !matches!(self.text.kind(), Kind::Word | Kind::Keyword) {
            return self.text.refuse("expected bare identifier or keyword");
        }
        self.text.advance();
        let name = cx.name(spelled);
        if cx.op_def(name).is_some() || spelled.contains('.') {
            return Ok(name);
        }
        let dialect = self.default_dialects.last().copied().unwrap_or("");
        Ok(cx.name(&format!("{dialect}.{spelled}")))
    }
    fn unknown_dialect(&self, at: usize, full: &str, what: String) -> Box<Diagnostic> {
        let dialect = full.split('.').next().unwrap_or("");
        let message = format!("Dialect `{dialect}' not found for custom op {what}");
        let mut known: Vec<_> = self.cx().dialects().map(|d| d.name.as_str()).collect();
        known.sort_unstable();
        let note = format!(
            "Available dialects: {} ; for more info on dialect registration see \
             https://mlir.llvm.org/getting_started/Faq/\
             #registered-loaded-dependent-whats-up-with-dialects-management",
            known.join(", ")
        );
        self.text.error_at(at, message).note(self.text.loc_at(at), note)
    }
    /// Makes the operation, after its location is read.
    fn finish_op(&mut self, name: OpName, loc: Loc, mut op: ParsedOp) -> Checked<OpId> {
        let cx = self.cx();
        let def = cx.op_def(name);
        let (properties, attrs) = split_attrs(cx, name, loc, &mut op)?;
        let state = OpState {
            name,
            loc: self.trailing_loc()?.or(op.loc).unwrap_or(loc),
            operands: op.operands,
            results: op.results,
            properties,
            attrs: Some(attrs),
            successors: op.successors,
            regions: op.regions,
        };
        if !def.is_some_and(OpDef::owns_body) {
            return Ok(self.body().create(state));
        }
        if !state.successors.is_empty() {
            let message = format!("'{}' op requires 0 successors", cx.op_name(name));
            return Err(Diagnostic::error(loc, message));
        }
        self.body().finish_root(state);
        let child = self.close_body();
        Ok(self.body().create_stub(Arc::new(child)))
    }
    /// Reads `loc(...)` after something, if it is there.
    pub fn trailing_loc(&mut self) -> Checked<Option<Loc>> {
        if !self.text.accept("loc") {
            return Ok(None);
        }
        self.text.expect("(", "expected '(' in location")?;
        let at = self.text.token.start;
        let spelling = self.text.spelling();
        let loc = if self.text.token.kind == Kind::Hash && !spelling.contains('.') {
            self.text.advance();
            match self.text.attr_aliases.get(&spelling[1..]) {
                Some(&(attr, _)) => self.as_loc(at, attr)?,
                None => {
                    self.late_locs.push((at, &spelling[1..]));
                    Loc::new_late(self.late_locs.len() - 1)
                }
            }
        } else {
            Loc::attribute(self.text.location()?)
        };
        self.text.expect(")", "expected ')' in location")?;
        Ok(Some(loc))
    }
    fn as_loc(&self, at: usize, attr: Attr) -> Checked<Loc> {
        if self.cx().location(attr).is_some() {
            return Ok(Loc::attribute(attr));
        }
        let shown = self.cx().show_attr(attr);
        self.text.fail_at(at, format!("expected location, but found '{shown}'"))
    }

    // ---- Regions and blocks ---------------------------------------------------------------------

    /// Reads `{...}`. If its names are isolated, they can be the same as names around it.
    pub fn region(&mut self, isolated_names: bool) -> Checked<RegionId> {
        self.region_with(&[], isolated_names)
    }
    /// Reads `{...}`, whose first block gets arguments that were read before.
    pub fn region_with(
        &mut self,
        args: &[Argument<'a>],
        isolated_names: bool,
    ) -> Checked<RegionId> {
        self.text.expect("{", "expected '{' to begin a region")?;
        let region = self.body().new_region();
        if !self.text.sees("}") || !args.is_empty() {
            self.text.enter()?;
            self.open_scope(isolated_names);
            self.entry_with(region, args)?;
            while !self.text.sees("}") {
                self.block(region, false)?;
            }
            self.close_scope().map_err(|errors| {
                let mut errors = errors.into_iter();
                let mut first = errors.next().expect("a scope fails with an error");
                first.more.extend(errors);
                Box::new(first)
            })?;
            self.text.leave();
        }
        self.text.advance();
        Ok(region)
    }
    /// Reads the first block of a region, whose arguments may have been read before.
    fn entry_with(&mut self, region: RegionId, args: &[Argument<'a>]) -> Checked {
        if args.first().is_some_and(|arg| arg.name.is_some()) {
            return self.named_entry(region, args);
        }
        self.block(region, true)?;
        let entry = self.body().entry(region);
        let read = entry.map_or(0, |entry| self.body().args(entry).len());
        if !args.is_empty() && read > args.len() {
            return self.text.wrong_token("entry block arguments were already defined");
        }
        Ok(())
    }
    /// Reads the first block of a region whose arguments have their names already.
    fn named_entry(&mut self, region: RegionId, args: &[Argument<'a>]) -> Checked {
        if self.text.token.kind == Kind::Caret {
            return self.text.fail("invalid block name in region with named arguments");
        }
        let block = self.body().append_block(region);
        for arg in args {
            let Some(name) = arg.name else { continue };
            if let Some(before) = self.names().values.get(&(name.name, name.number)).copied() {
                let message = format!("region entry argument '{}' is already in use", name.name);
                let error = self.text.error_at(name.at, message);
                let note = "previously referenced here";
                return Err(error.note(self.text.loc_at(before.at), note));
            }
            let loc = arg.loc.unwrap_or(self.text.loc_at(name.at));
            let value = self.body().add_arg(block, arg.ty, loc);
            self.define(name, value)?;
        }
        self.block_ops(block)
    }
    fn block(&mut self, region: RegionId, may_be_unnamed: bool) -> Checked {
        let at = self.text.token.start;
        let named = self.text.token.kind == Kind::Caret;
        if !named && may_be_unnamed {
            let block = self.body().append_block(region);
            return self.block_ops(block);
        }
        let name = self.text.expect_kind(Kind::Caret, "expected block name")?;
        let block = match self.block_names().names.get(name).copied() {
            Some(block) if self.block_names().awaited.remove(&block).is_some() => block,
            Some(_) => {
                let message = format!("redefinition of block '{name}'");
                return self.text.fail_at(at, message);
            }
            None => {
                let block = self.body().new_block();
                self.block_names().names.insert(name, block);
                block
            }
        };
        self.body().put_block(block, region, None);
        if let Some(kept) = self.name_to_keep(name, true) {
            self.body().set_block_name(block, Some(kept));
        }
        if self.text.sees("(") {
            self.block_args(block)?;
        }
        self.text.expect(":", "expected ':' after block name")?;
        self.block_ops(block)
    }
    fn block_args(&mut self, block: BlockId) -> Checked {
        self.text.advance();
        if self.text.accept(")") {
            return Ok(());
        }
        loop {
            let name = self.operand()?;
            self.text.expect(":", "expected ':' and type for SSA operand")?;
            let ty = self.text.ty()?;
            let loc = self.trailing_loc()?.unwrap_or(self.text.loc_at(name.at));
            let arg = self.body().add_arg(block, ty, loc);
            self.define(name, arg)?;
            if !self.text.accept(",") {
                break;
            }
        }
        self.text.literal(")")
    }
    fn block_ops(&mut self, block: BlockId) -> Checked {
        while self.text.token.kind != Kind::Caret && !self.text.sees("}") {
            self.op_at_end(block)?;
        }
        Ok(())
    }

    // ---- For operations with a syntax of their own ----------------------------------------------

    /// Whether the name of a value is next.
    #[must_use]
    pub fn sees_value(&self) -> bool {
        self.text.token.kind == Kind::Percent
    }
    /// Reads `%a`, or `%a: i32 {x.y}` if it is described in full, and a location if there is one.
    pub fn argument(&mut self, in_full: bool) -> Checked<Argument<'a>> {
        let at = self.text.token.start;
        let name = self.text.expect_kind(Kind::Percent, "expected SSA operand")?;
        if self.text.token.kind == Kind::Hash {
            return self.text.fail("result number not allowed in argument list");
        }
        let name = Some(Operand { name, number: 0, at });
        if !in_full {
            return Ok(Argument {
                name,
                ty: Type::NONE,
                attrs: Vec::new(),
                loc: self.trailing_loc()?,
            });
        }
        self.text.literal(":")?;
        self.argument_rest(name)
    }
    /// Reads `i32 {x.y}`, where a function without a body has an argument.
    pub fn argument_without_name(&mut self) -> Checked<Argument<'a>> {
        self.argument_rest(None)
    }
    fn argument_rest(&mut self, name: Option<Operand<'a>>) -> Checked<Argument<'a>> {
        let ty = self.text.ty()?;
        let attrs = if self.text.sees("{") { self.text.dict()? } else { Vec::new() };
        Ok(Argument { name, ty, attrs, loc: self.trailing_loc()? })
    }

    /// Reads `{...}`, if it is there. With a keyword, `attributes` has to be before it.
    pub fn optional_dict(&mut self, keyword: bool, op: &mut ParsedOp) -> Checked {
        if keyword && !self.text.accept("attributes") {
            return Ok(());
        }
        if keyword || self.text.sees("{") {
            op.attrs.extend(self.text.dict()?);
        }
        Ok(())
    }
    /// The names that the text gives to the results, one for each. Those of a group are the same.
    pub fn result_names(&self) -> impl Iterator<Item = &'a str> + '_ {
        let times = |&(name, count): &(Operand<'a>, u64)| {
            std::iter::repeat_n(&name.name[1..], usize::try_from(count).unwrap_or(usize::MAX))
        };
        self.given.iter().flat_map(times)
    }
    /// Reads an operation in the generic form into the end of a block.
    pub fn generic_op_in(&mut self, block: BlockId) -> Checked<OpId> {
        let around = self.current;
        let op = self.generic_op()?;
        self.current = around;
        self.body().put(op, Place::End(block));
        Ok(op)
    }
    /// Reads the rest of the generic form, after operands that were read before.
    pub fn generic_from_here(&mut self, operands: &[Operand<'a>], op: &mut ParsedOp) -> Checked {
        let (name, loc) = self.current.expect("an operation is being read");
        self.generic_rest(name, loc, operands, op)
    }
    /// Reads `@name`, if it is there.
    pub fn optional_symbol_name(&mut self) -> Option<Str> {
        (self.text.token.kind == Kind::At).then(|| self.text.symbol_name())
    }
}

impl Reader<'_> {
    /// Reads how many results share a name.
    fn result_count(&mut self) -> Checked<u64> {
        if !self.accept(":") {
            return Ok(1);
        }
        if self.token.kind != Kind::Integer {
            return self.wrong_token("expected integer number of results");
        }
        let Some(count) = u64_value(self.spelling()).filter(|&count| count > 0) else {
            return self.fail("expected named operation to have at least 1 result");
        };
        self.advance();
        Ok(count)
    }
    /// Reads a function type and gives its parts, without keeping the type. Any other type is given
    /// back.
    pub(super) fn signature(&mut self) -> Checked<Result<Signature, Type>> {
        if self.sees("(") {
            let mut inputs = Vec::new();
            self.list_in(Brackets::Round, "", |r| r.ty().map(|ty| inputs.push(ty)))?;
            self.expect("->", "expected '->' in function type")?;
            return Ok(Ok((inputs, self.function_results()?)));
        }
        let ty = self.ty()?;
        Ok(match self.cx.type_data(ty) {
            TypeData::Function { inputs, results } => Ok((inputs.to_vec(), results.to_vec())),
            _ => Err(ty),
        })
    }
}

/// The name of the operation whose result stands in for a value that is used before it is defined. No
/// text can have it.
pub(super) const STAND_IN: &str = "";

/// Sorts attributes into those that the declaration names and all others.
fn split_attrs(
    cx: &Context,
    name: OpName,
    loc: Loc,
    op: &mut ParsedOp,
) -> Checked<(Option<Attr>, Attr)> {
    let Some(def) = cx.op_def(name) else {
        return Ok((op.properties, cx.dict(std::mem::take(&mut op.attrs))));
    };
    let shape = def.shape.as_deref();
    let is_known = |entry: &(Str, Attr)| def.properties.iter().any(|p| p == cx.text(entry.0));
    let is_its_own = |entry: &(Str, Attr)| {
        is_known(entry) && !shape.is_some_and(|shape| shape.has_property(cx.text(entry.0)))
    };
    let (mut properties, mut others): (Vec<_>, Vec<_>) =
        std::mem::take(&mut op.attrs).into_iter().partition(is_its_own);
    // Sizes that can't be right are dropped here, as in MLIR.
    for (name, count) in shape.into_iter().flat_map(Shape::segments) {
        properties
            .retain(|&(key, sizes)| cx.text(key) != name || cx.i32_count(sizes) == Some(count));
    }
    properties.append(&mut op.own);
    if let Some(given) = op.properties {
        let given = with_new_names(cx, given);
        let kept = kept_properties(cx, name, given).map_err(|problem| {
            let (given, name) = (cx.show_attr(given), cx.op_name(name));
            let message = format!("invalid properties {given} for op {name}: {problem}");
            Diagnostic::error(loc, message)
        })?;
        properties.extend(cx.entries(kept).iter().copied().filter(is_known));
    }
    cx.add_defaults(name, &mut properties, &mut others);
    let properties = Some(cx.dict(properties)).filter(|&all| all != Attr::EMPTY);
    Ok((properties, cx.dict(others)))
}

/// What is kept for the properties that `<{...}>` gives, or what is wrong with them.
fn kept_properties(cx: &Context, name: OpName, given: Attr) -> Result<Attr, String> {
    let Some((def, dialect)) = cx.op_def(name).zip(cx.op_dialect(name)) else { return Ok(given) };
    if def.properties.is_empty() {
        return Err("this operation has empty properties".to_owned());
    }
    if !matches!(cx.attr_data(given), AttrData::Dict(_)) {
        return Err("expected DictionaryAttr to set properties".to_owned());
    }
    def.shape.as_ref().map_or(Ok(given), |shape| shape.kept_properties(cx, dialect, given))
}

/// Older files call the sizes of segments by other names.
fn with_new_names(cx: &Context, given: Attr) -> Attr {
    let old = [
        ("operand_segment_sizes", "operandSegmentSizes"),
        ("result_segment_sizes", "resultSegmentSizes"),
    ];
    let renamed = |name: Str| old.iter().find(|(old, _)| cx.text(name) == *old);
    let entries = cx.entries(given);
    if !entries.iter().any(|entry| renamed(entry.0).is_some()) {
        return given;
    }
    let rename = |&(name, value): &(Str, Attr)| match renamed(name) {
        Some((_, new)) => (cx.str(new), value),
        None => (name, value),
    };
    cx.dict(entries.iter().map(rename).collect())
}
