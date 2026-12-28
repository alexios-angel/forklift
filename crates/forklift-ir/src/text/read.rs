//! Reads types, attributes and locations.
//!
//! The grammar and the messages are those of `mlir/lib/AsmParser` in LLVM 23.1.4: `Parser.cpp`,
//! `TypeParser.cpp`, `AttributeParser.cpp`, `LocationParser.cpp` and `DialectSymbolParser.cpp`.

use std::borrow::Cow;
use std::ops::Range;

use rustc_hash::{FxHashMap, FxHashSet};

use super::bytes_to_text;
use super::lex::{Kind, Lexer, Token, string_value};
use crate::affine::AffineMap;
use crate::context::Context;
use crate::data::{Attr, AttrData, DYNAMIC, Location, Sign, Str, Type, TypeData};
use crate::float::{Float, FloatKind, Round};
use crate::int::Int;
use crate::location::{Checked, Diagnostic, Loc};

/// How deep things can be nested in a file. A deeper one could use up the stack.
const MAX_DEPTH: u32 = 256;

/// Reads text. A dialect's own syntax is read through it too.
pub struct Reader<'a> {
    pub(super) cx: &'a Context,
    pub(super) source: u32,
    lexer: Lexer<'a>,
    /// The next token.
    pub(crate) token: Token,
    /// The operation whose own syntax is being read.
    pub(super) own_syntax_of: Option<&'a str>,
    /// What follows the name of the declared type or attribute that is being read.
    symbol: Range<usize>,
    pub(super) attr_aliases: FxHashMap<&'a str, (Attr, u32)>,
    pub(super) type_aliases: FxHashMap<&'a str, (Type, u32)>,
    distinct: FxHashMap<u64, Attr>,
    depth: u32,
    /// How deep the last alias went, counting the aliases that it uses.
    deepest: u32,
}

/// The brackets around a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Brackets {
    /// `(...)`
    Round,
    /// `[...]`
    Square,
    /// `{...}`
    Curly,
}

impl Brackets {
    pub(super) fn marks(self) -> (&'static str, &'static str) {
        match self {
            Self::Round => ("(", ")"),
            Self::Square => ("[", "]"),
            Self::Curly => ("{", "}"),
        }
    }
}

/// Reads the text of a type and nothing else.
///
/// # Errors
/// What is wrong with the text.
pub fn parse_type(cx: &Context, text: &str) -> Checked<Type> {
    parse_all(cx, text, Reader::ty)
}

/// Reads the text of an attribute and nothing else.
///
/// # Errors
/// What is wrong with the text.
pub fn parse_attr(cx: &Context, text: &str) -> Checked<Attr> {
    parse_all(cx, text, Reader::attr)
}

fn parse_all<'a, T>(
    cx: &'a Context,
    text: &str,
    read: impl FnOnce(&mut Reader<'a>) -> Checked<T>,
) -> Checked<T> {
    if u32::try_from(text.len()).is_err() {
        return Err(Diagnostic::error(Loc::UNKNOWN, "a text of 4 GB or more isn't supported"));
    }
    let mut reader = Reader::new(cx, cx.add_source("<string>", text), 0..text.len());
    let result = read(&mut reader)?;
    if reader.token.kind != Kind::End {
        return reader.fail("expected the end of the text");
    }
    Ok(result)
}

/// Where the token ends that begins at a place in a text. If none does, that is the place itself.
#[must_use]
pub fn token_end(text: &str, at: usize) -> usize {
    if !text.is_char_boundary(at) {
        return at;
    }
    let token = Lexer::new(text, at).next();
    if token.start == at { token.end } else { at }
}

impl<'a> Reader<'a> {
    pub(super) fn new(cx: &'a Context, source: u32, part: Range<usize>) -> Self {
        let mut lexer = Lexer::new(&cx.source(source).text[..part.end], part.start);
        let token = lexer.next();
        Self {
            cx,
            source,
            lexer,
            token,
            own_syntax_of: None,
            symbol: 0..0,
            attr_aliases: FxHashMap::default(),
            type_aliases: FxHashMap::default(),
            distinct: FxHashMap::default(),
            depth: 0,
            deepest: 0,
        }
    }
    /// The context that what is read goes to.
    #[must_use]
    pub fn context(&self) -> &'a Context {
        self.cx
    }

    // ---- Tokens ---------------------------------------------------------------------------------

    /// The text of the next token.
    #[must_use]
    pub fn spelling(&self) -> &'a str {
        &self.lexer.text[self.token.start..self.token.end]
    }
    /// What the next token is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.token.kind
    }
    /// Where the next token begins.
    #[must_use]
    pub fn place(&self) -> usize {
        self.token.start
    }
    /// Goes past the next token.
    pub fn advance(&mut self) {
        self.token = self.lexer.next();
    }
    /// Goes on reading at another place, where a token begins.
    pub fn go_to(&mut self, at: usize) {
        self.lexer = Lexer::new(self.lexer.text, at);
        self.advance();
    }
    /// Whether the next token is this mark or word.
    #[must_use]
    pub fn sees(&self, text: &str) -> bool {
        match self.token.kind {
            Kind::Mark(mark) => mark == text,
            Kind::Word | Kind::Keyword | Kind::IntType => self.spelling() == text,
            _ => false,
        }
    }
    /// Goes past this mark or word, if it is next.
    pub fn accept(&mut self, text: &str) -> bool {
        let seen = self.sees(text);
        if seen {
            self.advance();
        }
        seen
    }
    /// Goes past this mark or word, which has to be next.
    pub fn expect(&mut self, text: &str, message: &str) -> Checked {
        if self.accept(text) { Ok(()) } else { self.wrong_token(message) }
    }
    /// Goes past a mark or word of a dialect's own syntax, which has to be next.
    ///
    /// # Errors
    /// If something else is next. As in MLIR, only a missing mark is looked for at the end of the
    /// line before.
    pub fn literal(&mut self, text: &str) -> Checked {
        let is_word = text.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic());
        let message = format!("expected '{text}'");
        match self.accept(text) {
            true => Ok(()),
            false if is_word => self.refuse(message),
            false => self.wrong_token(message),
        }
    }
    /// Goes past a token of this kind, which has to be next, and gives its text.
    pub fn expect_kind(&mut self, kind: Kind, message: &str) -> Checked<&'a str> {
        if self.token.kind != kind {
            return self.wrong_token(message);
        }
        let spelling = self.spelling();
        self.advance();
        Ok(spelling)
    }
    /// Whether the next token is a word of any kind.
    #[must_use]
    pub fn sees_word(&self) -> bool {
        matches!(self.token.kind, Kind::Word | Kind::Keyword | Kind::IntType)
    }
    /// Reads a word, if one is next.
    pub fn accept_word(&mut self) -> Option<&'a str> {
        let word = self.sees_word().then(|| self.spelling())?;
        self.advance();
        Some(word)
    }
    /// Reads a text in quotes, if one is next.
    pub fn accept_string(&mut self) -> Option<String> {
        let text = (self.token.kind == Kind::String).then(|| string_value(self.spelling()))?;
        self.advance();
        Some(text)
    }

    // ---- Errors ---------------------------------------------------------------------------------

    /// The place in the text as a location.
    #[must_use]
    pub fn loc_at(&self, at: usize) -> Loc {
        Loc::place(self.source, at)
    }
    /// An error about the next token in a dialect's own syntax.
    ///
    /// # Errors
    /// Always. In the syntax of an operation, its name comes first.
    pub fn refuse<T>(&self, message: impl Into<String>) -> Checked<T> {
        self.refuse_at(self.place(), message)
    }
    /// An error about a place in a dialect's own syntax.
    ///
    /// # Errors
    /// Always. In the syntax of an operation, its name comes first.
    pub fn refuse_at<T>(&self, at: usize, message: impl Into<String>) -> Checked<T> {
        self.fail_at(at, self.with_op(message.into()))
    }
    /// Adds what the reader of a larger part has to say about the failure of a smaller one.
    #[must_use]
    pub fn also_refuse(
        &self,
        mut error: Box<Diagnostic>,
        at: usize,
        message: String,
    ) -> Box<Diagnostic> {
        error.more.push(*self.error_at(at, self.with_op(message)));
        error
    }
    /// A message about a dialect's own syntax, with the operation that it belongs to.
    pub(super) fn with_op(&self, message: String) -> String {
        match self.own_syntax_of {
            Some(op) => format!("custom op '{op}' {message}"),
            None => message,
        }
    }
    /// An error about a place. If the next token is no token, that is the error.
    pub(crate) fn fail_at<T>(&self, at: usize, message: impl Into<String>) -> Checked<T> {
        Err(self.error_at(at, message))
    }
    pub(super) fn error_at(&self, at: usize, message: impl Into<String>) -> Box<Diagnostic> {
        match self.lexer.error {
            Some((at, message)) if self.token.kind == Kind::Error => {
                Diagnostic::error(self.loc_at(at), message)
            }
            _ => Diagnostic::error(self.loc_at(at), message),
        }
    }
    /// The place of the next token or, at the end, of the last character.
    fn here(&self) -> usize {
        let is_end = self.token.kind == Kind::End;
        if is_end { self.token.start.saturating_sub(1) } else { self.token.start }
    }
    /// An error about the next token.
    pub(crate) fn fail<T>(&self, message: impl Into<String>) -> Checked<T> {
        self.fail_at(self.here(), message)
    }
    /// An error about something that isn't there. If the next token begins a line, the place is the
    /// end of what comes before it.
    pub(crate) fn wrong_token<T>(&self, message: impl Into<String>) -> Checked<T> {
        let mut before = &self.lexer.text[..self.floor(self.here())];
        loop {
            before = before.trim_end_matches([' ', '\t']);
            if before.is_empty() {
                return self.fail(message);
            }
            let Some(rest) = before.strip_suffix(['\n', '\r']) else {
                return self.fail_at(before.len(), message);
            };
            let line_start = rest.rfind(['\n', '\r']).unwrap_or(0);
            let comment = comment_start(&rest[line_start..]);
            before = comment.map_or(rest, |at| &rest[..line_start + at]);
        }
    }
    /// A place at which the text can be cut.
    fn floor(&self, at: usize) -> usize {
        (0..=at).rev().find(|&at| self.lexer.text.is_char_boundary(at)).unwrap_or(0)
    }
    /// Reads something that can be inside another of its kind.
    pub(super) fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Checked<T>) -> Checked<T> {
        self.enter()?;
        let result = read(self);
        self.leave();
        result
    }
    /// Notes that what follows is inside something, until [`Reader::leave`].
    pub(super) fn enter(&mut self) -> Checked {
        self.reach(self.depth + 1)?;
        self.depth += 1;
        Ok(())
    }
    pub(super) fn leave(&mut self) {
        self.depth -= 1;
    }
    fn reach(&mut self, depth: u32) -> Checked {
        if depth > MAX_DEPTH {
            return self.fail(format!("nested more than {MAX_DEPTH} levels deep"));
        }
        self.deepest = self.deepest.max(depth);
        Ok(())
    }
    /// Reads the value of an alias, and tells how deep it goes.
    pub(super) fn alias_value<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Checked<T>,
    ) -> Checked<(T, u32)> {
        self.deepest = 0;
        let value = read(self)?;
        Ok((value, self.deepest))
    }

    // ---- Lists ----------------------------------------------------------------------------------

    /// Reads things with commas between them, at least one.
    pub fn list(&mut self, mut each: impl FnMut(&mut Self) -> Checked) -> Checked {
        each(self)?;
        while self.accept(",") {
            each(self)?;
        }
        Ok(())
    }
    /// Reads things with commas between them and brackets around them. The context ends the
    /// messages.
    pub fn list_in(
        &mut self,
        brackets: Brackets,
        context: &str,
        each: impl FnMut(&mut Self) -> Checked,
    ) -> Checked {
        let (open, close) = brackets.marks();
        self.expect(open, &format!("expected '{open}'{context}"))?;
        if self.accept(close) {
            return Ok(());
        }
        self.list(each)?;
        self.expect(close, &format!("expected '{close}'{context}"))
    }
    /// Reads things with commas between them up to a mark.
    pub fn list_until(
        &mut self,
        close: &str,
        may_be_empty: bool,
        each: impl FnMut(&mut Self) -> Checked,
    ) -> Checked {
        if self.sees(close) {
            if !may_be_empty {
                return self.wrong_token("expected list element");
            }
            self.advance();
            return Ok(());
        }
        self.list(each)?;
        self.expect(close, &format!("expected ',' or '{close}'"))
    }

    // ---- Types ----------------------------------------------------------------------------------

    /// Whether the next token can begin a type.
    #[must_use]
    pub fn sees_type(&self) -> bool {
        match self.token.kind {
            Kind::IntType | Kind::Exclamation | Kind::Mark("(") => true,
            Kind::Keyword => {
                let word = self.spelling();
                let named = ["memref", "tensor", "complex", "tuple", "vector", "index", "none"];
                named.contains(&word) || word == "token" || FloatKind::from_name(word).is_some()
            }
            _ => false,
        }
    }
    /// Reads a type.
    pub fn ty(&mut self) -> Checked<Type> {
        self.nested(|r| if r.sees("(") { r.function_type() } else { r.non_function_type() })
    }
    /// Reads types with commas between them, at least one.
    pub fn types(&mut self) -> Checked<Vec<Type>> {
        let mut types = Vec::new();
        self.list(|r| r.ty().map(|ty| types.push(ty)))?;
        Ok(types)
    }
    fn types_in_parens(&mut self) -> Checked<Vec<Type>> {
        self.literal("(")?;
        if self.accept(")") {
            return Ok(Vec::new());
        }
        let types = self.types()?;
        self.literal(")")?;
        Ok(types)
    }
    fn function_type(&mut self) -> Checked<Type> {
        let inputs = self.types_in_parens()?;
        self.expect("->", "expected '->' in function type")?;
        let results = self.function_results()?;
        Ok(self.cx.function_type(&inputs, &results))
    }
    /// Reads one type, or several in parentheses.
    pub fn function_results(&mut self) -> Checked<Vec<Type>> {
        if self.sees("(") {
            self.types_in_parens()
        } else {
            Ok(vec![self.nested(Self::non_function_type)?])
        }
    }
    pub(crate) fn non_function_type(&mut self) -> Checked<Type> {
        let at = self.token.start;
        match self.token.kind {
            Kind::IntType => self.int_type(),
            Kind::Exclamation => self.extended_type(),
            Kind::Keyword => {
                let word = self.spelling();
                let simple = match word {
                    "index" => Some(Type::INDEX),
                    "none" => Some(Type::NONE),
                    "token" => Some(Type::TOKEN),
                    _ => FloatKind::from_name(word).map(|kind| self.cx.float_type(kind)),
                };
                if simple.is_some() {
                    self.advance();
                }
                match (simple, word) {
                    (Some(ty), _) => Ok(ty),
                    (_, "memref") => self.memref_type(at),
                    (_, "tensor") => self.tensor_type(),
                    (_, "vector") => self.vector_type(at),
                    (_, "complex") => self.complex_type(),
                    (_, "tuple") => self.tuple_type(),
                    _ => self.wrong_token("expected non-function type"),
                }
            }
            _ => self.wrong_token("expected non-function type"),
        }
    }
    fn int_type(&mut self) -> Checked<Type> {
        let spelling = self.spelling();
        let (sign, digits) = match spelling.split_at(1) {
            ("s", rest) => (Sign::Signed, &rest[1..]),
            ("u", rest) => (Sign::Unsigned, &rest[1..]),
            (_, rest) => (Sign::None, rest),
        };
        let Ok(width) = digits.parse::<u32>() else { return self.fail("invalid integer width") };
        if width > MAX_INT_WIDTH {
            let message = format!("integer bitwidth is limited to {MAX_INT_WIDTH} bits");
            return self.fail(message);
        }
        self.advance();
        Ok(self.cx.ty(TypeData::Integer { width, sign }))
    }
    fn complex_type(&mut self) -> Checked<Type> {
        self.advance();
        self.expect("<", "expected '<' in complex type")?;
        let at = self.token.start;
        let element = self.ty()?;
        self.expect(">", "expected '>' in complex type")?;
        let data = self.cx.type_data(element);
        if !matches!(data, TypeData::Float(_) | TypeData::Integer { .. }) {
            return self.fail_at(at, "invalid element type for complex");
        }
        Ok(self.cx.ty(TypeData::Complex(element)))
    }
    fn tuple_type(&mut self) -> Checked<Type> {
        self.advance();
        self.expect("<", "expected '<' in tuple type")?;
        let mut items = Vec::new();
        if !self.accept(">") {
            items = self.types()?;
            self.expect(">", "expected '>' in tuple type")?;
        }
        Ok(self.cx.ty(TypeData::Tuple(items.into())))
    }
    fn vector_type(&mut self, at: usize) -> Checked<Type> {
        self.advance();
        self.expect("<", "expected '<' in vector type")?;
        let (mut shape, mut scalable) = (Vec::new(), Vec::new());
        while self.token.kind == Kind::Integer || self.sees("[") {
            let scales = self.accept("[");
            shape.push(self.dimension()?);
            if scales && !self.accept("]") {
                return self.wrong_token("missing ']' closing scalable dimension");
            }
            scalable.push(scales);
            self.dimension_x()?;
        }
        let element = self.ty()?;
        self.expect(">", "expected '>' in vector type")?;
        let cx = self.cx;
        let fits = matches!(
            cx.type_data(element),
            TypeData::Integer { .. } | TypeData::Index | TypeData::Float(_)
        ) || is_dialect_type(cx, element);
        if !fits {
            let message = "failed to verify 'elementType': VectorElementTypeInterface instance";
            return self.fail_at(at, message);
        }
        if shape.iter().any(|&size| size <= 0) {
            let shown = sizes(&shape);
            let message = format!("vector types must have positive constant sizes but got {shown}");
            return self.fail_at(at, message);
        }
        Ok(cx.ty(TypeData::Vector { shape: shape.into(), scalable: scalable.into(), element }))
    }
    fn tensor_type(&mut self) -> Checked<Type> {
        self.advance();
        self.expect("<", "expected '<' in tensor type")?;
        let shape = self.shape_or_star()?;
        let at = self.token.start;
        let element = self.ty()?;
        let mut encoding = None;
        if self.accept(",") && self.sees_attr() {
            encoding = Some(self.attr()?);
        }
        self.expect(">", "expected '>' in tensor type")?;
        let cx = self.cx;
        let bad = matches!(
            cx.type_data(element),
            TypeData::None
                | TypeData::Token
                | TypeData::Function { .. }
                | TypeData::Tuple(_)
                | TypeData::Tensor { .. }
                | TypeData::UnrankedTensor { .. }
                | TypeData::MemRef { .. }
                | TypeData::UnrankedMemRef { .. }
        );
        if bad {
            return self.fail_at(at, "invalid tensor element type");
        }
        match shape {
            Some(shape) => Ok(cx.ty(TypeData::Tensor { shape: shape.into(), element, encoding })),
            None if encoding.is_some() => self.fail("cannot apply encoding to unranked tensor"),
            None => Ok(cx.ty(TypeData::UnrankedTensor { element })),
        }
    }
    fn memref_type(&mut self, at: usize) -> Checked<Type> {
        self.advance();
        self.expect("<", "expected '<' in memref type")?;
        let shape = self.shape_or_star()?;
        let element_at = self.token.start;
        let element = self.ty()?;
        let cx = self.cx;
        if !fits_in_memref(cx.type_data(element)) {
            return self.fail_at(element_at, "invalid memref element type");
        }
        let (layout, space) = self.memref_extras(shape.is_some())?;
        let bad_space = space.is_some_and(|space| !is_memory_space(cx.attr_data(space)));
        let message = "unsupported memory space Attribute";
        let Some(shape) = shape else {
            if bad_space {
                return self.fail_at(at, message);
            }
            return Ok(cx.ty(TypeData::UnrankedMemRef { element, space }));
        };
        let rank = u32::try_from(shape.len()).unwrap_or(u32::MAX);
        let layout = layout.unwrap_or_else(|| cx.map_attr(AffineMap::identity(rank)));
        self.check_layout(at, layout, shape.len())?;
        if bad_space {
            return self.fail_at(at, message);
        }
        Ok(cx.ty(TypeData::MemRef { shape: shape.into(), element, layout, space }))
    }
    /// Reads the layout and the memory space of a memref, and its `>`.
    fn memref_extras(&mut self, ranked: bool) -> Checked<(Option<Attr>, Option<Attr>)> {
        let (mut layout, mut space) = (None, None);
        if self.accept(">") {
            return Ok((layout, space));
        }
        self.expect(",", "expected ',' or '>' in memref type")?;
        self.list_until(">", false, |r| {
            let attr = r.attr()?;
            let is_layout =
                matches!(r.cx.attr_data(attr), AttrData::Map(_) | AttrData::Strided { .. });
            if is_layout && !ranked {
                return r.fail("cannot have affine map for unranked memref type");
            }
            if is_layout && space.is_some() {
                return r.fail("expected memory space to be last in memref type");
            }
            if space.is_some() {
                return r.fail("multiple memory spaces specified in memref type");
            }
            *(if is_layout { &mut layout } else { &mut space }) = Some(attr);
            Ok(())
        })?;
        // A zero is the default memory space, which isn't kept.
        Ok((layout, space.filter(|&space| !is_default_space(self.cx, space))))
    }
    fn check_layout(&self, at: usize, layout: Attr, rank: usize) -> Checked {
        match self.cx.attr_data(layout) {
            AttrData::Map(map) if map.dims as usize != rank => {
                let message = format!(
                    "memref layout mismatch between rank and affine map: {rank} != {}",
                    map.dims
                );
                self.fail_at(at, message)
            }
            AttrData::Strided { strides, .. } if strides.len() != rank => {
                self.fail_at(at, "expected the number of strides to match the rank")
            }
            _ => Ok(()),
        }
    }
    /// Reads `*x`, or the sizes that are known.
    fn shape_or_star(&mut self) -> Checked<Option<Vec<i64>>> {
        if self.accept("*") {
            self.dimension_x()?;
            return Ok(None);
        }
        let mut shape = Vec::new();
        while self.sees_size() {
            shape.push(self.size()?);
            self.dimension_x()?;
        }
        Ok(Some(shape))
    }
    /// Reads sizes such as `4x?x8`. There can be none.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn sizes(&mut self) -> Checked<Vec<i64>> {
        let mut sizes = Vec::new();
        if self.sees_size() {
            sizes.push(self.size()?);
            while self.token.kind == Kind::Word && self.spelling().starts_with('x') {
                self.dimension_x()?;
                sizes.push(self.size()?);
            }
        }
        Ok(sizes)
    }
    fn sees_size(&self) -> bool {
        self.token.kind == Kind::Integer || self.sees("?")
    }
    fn size(&mut self) -> Checked<i64> {
        if self.accept("?") { Ok(DYNAMIC) } else { self.dimension() }
    }
    fn dimension(&mut self) -> Checked<i64> {
        let spelling = self.spelling();
        if spelling.starts_with("0x") {
            // `0xf32` is the size 0, an `x` and then `f32`.
            self.go_to(self.token.start + 1);
            return Ok(0);
        }
        let Ok(size) = spelling.parse::<i64>() else { return self.fail("invalid dimension") };
        self.advance();
        Ok(size)
    }
    /// Reads the `x` after a size, which can be the start of a longer word.
    fn dimension_x(&mut self) -> Checked {
        if self.token.kind != Kind::Word || !self.spelling().starts_with('x') {
            return self.wrong_token("expected 'x' in dimension list");
        }
        self.go_to(self.token.start + 1);
        Ok(())
    }

    // ---- What dialects define, and aliases ------------------------------------------------------

    fn extended_type(&mut self) -> Checked<Type> {
        match self.extended_symbol()? {
            Symbol::Alias(name) => match self.type_aliases.get(name) {
                Some(&(ty, depth)) => self.reach(self.depth + depth).map(|()| ty),
                None => self.wrong_token(format!("undefined symbol alias id '{name}'")),
            },
            Symbol::Dialect { dialect, text, at, body } => {
                match self.cx.type_number(dialect, symbol_name(text)) {
                    Some(definition) => self.declared_type(definition, text, body),
                    None => self.opaque_type(dialect, text, at),
                }
            }
        }
    }
    fn declared_type(&mut self, definition: u32, text: &str, body: usize) -> Checked<Type> {
        let cx = self.cx;
        self.declared_symbol(body + symbol_name(text).len()..body + text.len(), |r| {
            let (dialect, def) = cx.type_def(definition);
            let params = r.declared_params(dialect, def, None)?;
            Ok(cx.ty(TypeData::Dialect { definition, params }))
        })
    }
    fn opaque_type(&self, dialect: &str, text: &'a str, at: usize) -> Checked<Type> {
        let cx = self.cx;
        match cx.dialect(dialect) {
            Some(known) if known.types.is_empty() => {
                return self
                    .fail_at(at, format!("dialect '{dialect}' provides no type parsing hook"));
            }
            Some(_) => {
                let name = symbol_name(text);
                return self.fail_at(at, format!("unknown  type `{name}` in dialect `{dialect}`"));
            }
            None => {}
        }
        self.check_unregistered(at, dialect, || format!("`!{dialect}<\"{text}\">` type"))?;
        let text = cx.str(&self.without_aliases(text, at)?);
        Ok(cx.ty(TypeData::Opaque { dialect: cx.str(dialect), text }))
    }
    fn extended_attr(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let attr = match self.extended_symbol()? {
            Symbol::Alias(name) => match self.attr_aliases.get(name) {
                Some(&(attr, depth)) => self.reach(self.depth + depth).map(|()| attr)?,
                None => return self.wrong_token(format!("undefined symbol alias id '{name}'")),
            },
            Symbol::Dialect { dialect, text, at, body } => {
                let ty = if self.accept(":") { Some(self.ty()?) } else { ty };
                match self.cx.attr_number(dialect, symbol_name(text)) {
                    Some(definition) => self.declared_attr(definition, text, body, ty)?,
                    None => self.opaque_attr(dialect, text, at, ty.unwrap_or(Type::NONE))?,
                }
            }
        };
        match (ty, self.cx.attr_type(attr)) {
            (Some(want), Some(got)) if want != got => self.fail(format!(
                "attribute type different than expected: expected {}, but got {}",
                self.cx.quoted(want),
                self.cx.quoted(got)
            )),
            _ => Ok(attr),
        }
    }
    fn opaque_attr(&self, dialect: &str, text: &'a str, at: usize, ty: Type) -> Checked<Attr> {
        let cx = self.cx;
        match cx.dialect(dialect) {
            Some(known) if known.attrs.is_empty() => {
                return self.fail_at(
                    at,
                    format!("dialect '{dialect}' provides no attribute parsing hook"),
                );
            }
            Some(_) => {
                let name = symbol_name(text);
                return self
                    .fail_at(at, format!("unknown attribute `{name}` in dialect `{dialect}`"));
            }
            None => {}
        }
        self.check_unregistered(at, dialect, || {
            format!("#{dialect}<\"{text}\"> : {} attribute", cx.quoted(ty))
        })?;
        let text = cx.str(&self.without_aliases(text, at)?);
        Ok(cx.attr(AttrData::Opaque { dialect: cx.str(dialect), text, ty }))
    }
    fn declared_attr(
        &mut self,
        definition: u32,
        text: &str,
        body: usize,
        ty: Option<Type>,
    ) -> Checked<Attr> {
        let cx = self.cx;
        self.declared_symbol(body + symbol_name(text).len()..body + text.len(), |r| {
            let (dialect, def) = cx.attr_def(definition);
            let params = r.declared_params(dialect, def, ty)?;
            Ok(cx.attr(AttrData::Dialect { definition, params }))
        })
    }
    /// Writes out the aliases in the text of an unknown dialect. Nobody could find them later: the
    /// text is kept as it is, and the printer chooses names of its own. MLIR loses them.
    fn without_aliases(&self, text: &'a str, at: usize) -> Checked<Cow<'a, str>> {
        /// Aliases in aliases can double the length each time.
        const LONGEST: usize = 1 << 20;
        let mut lexer = Lexer::new(text, 0);
        let mut out = String::new();
        let mut copied = 0;
        loop {
            let Token { kind, start, end } = lexer.next();
            let value = match kind {
                Kind::End => break,
                _ if text.as_bytes().get(end) == Some(&b'<') => None,
                Kind::Hash => {
                    let alias = self.attr_aliases.get(&text[start + 1..end]);
                    alias.map(|alias| self.cx.show_attr(alias.0))
                }
                Kind::Exclamation => {
                    let alias = self.type_aliases.get(&text[start + 1..end]);
                    alias.map(|alias| self.cx.show_type(alias.0))
                }
                _ => None,
            };
            let Some(value) = value else { continue };
            out += &text[copied..start];
            out += &value;
            copied = end;
            if out.len() > LONGEST {
                return self.fail_at(at, "text of an unknown dialect is too long without aliases");
            }
        }
        if copied == 0 {
            return Ok(Cow::Borrowed(text));
        }
        out += &text[copied..];
        Ok(Cow::Owned(out))
    }
    fn check_unregistered(
        &self,
        at: usize,
        dialect: &str,
        what: impl FnOnce() -> String,
    ) -> Checked {
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
        if dialect.is_empty()
            || dialect.starts_with(|c: char| c.is_ascii_digit())
            || !dialect.chars().all(valid)
        {
            return self.fail_at(at, format!("invalid dialect namespace '\"{dialect}\"'"));
        }
        if !self.cx.allows_unregistered() {
            let what = what();
            return self.fail_at(
                at,
                format!(
                    "{what} created with unregistered dialect. If this is intended, please call \
                 allowUnregisteredDialects() on the MLIRContext, or use \
                 -allow-unregistered-dialect with the MLIR opt tool used"
                ),
            );
        }
        Ok(())
    }
    /// Reads what follows the name of a declared type or attribute, which was passed as a whole
    /// before. Then goes back to where the reader was.
    fn declared_symbol<T>(
        &mut self,
        text: Range<usize>,
        read: impl FnOnce(&mut Self) -> Checked<T>,
    ) -> Checked<T> {
        let after = self.token.start;
        self.go_to(text.start);
        let end = text.end;
        let outer = std::mem::replace(&mut self.symbol, text);
        // Written in full, it is no part of an operation's own syntax.
        let around = self.own_syntax_of.take();
        let value = self.nested(read)?;
        if self.token.start < end {
            return self.fail("expected the end of the attribute or type");
        }
        self.own_syntax_of = around;
        self.symbol = outer;
        self.go_to(after);
        Ok(value)
    }
    /// Takes all that follows the name of a declared type or attribute as it is written, for one
    /// that reads its parameters elsewhere. Only aliases are written out.
    ///
    /// # Errors
    /// The text is too long without its aliases.
    pub fn text_after_name(&mut self) -> Checked<Cow<'a, str>> {
        let Range { start, end } = self.symbol;
        self.go_to(end);
        self.without_aliases(&self.lexer.text[start..end], start)
    }
    /// Reads `#name`, `#dialect<text>` or `#dialect.name<text>`, and the same with `!`.
    fn extended_symbol(&mut self) -> Checked<Symbol<'a>> {
        let Token { start, end, .. } = self.token;
        let name = &self.spelling()[1..];
        self.advance();
        let has_body = self.sees("<") && self.token.start == end;
        let text = self.lexer.text;
        let Some(dot) = name.find('.') else {
            if !has_body {
                return Ok(Symbol::Alias(name));
            }
            let close = self.symbol_body(end)?;
            let body = &text[end + 1..close - 1];
            return Ok(Symbol::Dialect { dialect: name, text: body, at: start, body: end + 1 });
        };
        let body_start = start + 1 + dot + 1;
        let close = if has_body { self.symbol_body(end)? } else { end };
        let text = &text[body_start..close];
        Ok(Symbol::Dialect { dialect: &name[..dot], text, at: body_start, body: body_start })
    }
    /// Goes past `<...>`, in which all brackets have to match, and gives the end.
    fn symbol_body(&mut self, start: usize) -> Checked<usize> {
        let bytes = self.lexer.text.as_bytes();
        let mut open = vec![b'>'];
        let mut at = start + 1;
        while !open.is_empty() {
            let byte = bytes.get(at).copied().unwrap_or(0);
            at += 1;
            match byte {
                b'<' => open.push(b'>'),
                b'[' => open.push(b']'),
                b'(' => open.push(b')'),
                b'{' => open.push(b'}'),
                b'-' if bytes.get(at) == Some(&b'>') => at += 1,
                b'"' => at = self.string_end(at - 1)?,
                b'>' | b']' | b')' | b'}' if open.last() == Some(&byte) => drop(open.pop()),
                b'>' | b']' | b')' | b'}' | 0 => return self.unbalanced(open.last()),
                _ => {}
            }
        }
        self.go_to(at);
        Ok(at)
    }
    fn unbalanced<T>(&self, wanted: Option<&u8>) -> Checked<T> {
        let open = match wanted {
            Some(b']') => '[',
            Some(b')') => '(',
            Some(b'}') => '{',
            _ => '<',
        };
        self.fail(format!("unbalanced '{open}' character in pretty dialect name"))
    }
    /// Goes past a string and gives its end.
    fn string_end(&mut self, start: usize) -> Checked<usize> {
        self.go_to(start);
        if self.token.kind != Kind::String {
            return self.fail("expected string");
        }
        Ok(self.token.end)
    }

    // ---- Attributes -----------------------------------------------------------------------------

    /// Whether the next token can begin an attribute, where one doesn't have to be.
    #[must_use]
    pub fn sees_attr(&self) -> bool {
        let words = [
            "affine_map",
            "affine_set",
            "dense",
            "dense_resource",
            "false",
            "loc",
            "sparse",
            "true",
            "unit",
        ];
        match self.token.kind {
            Kind::At | Kind::Float | Kind::Integer | Kind::Hash | Kind::String => true,
            Kind::Mark("{" | "[" | "-") => true,
            Kind::Keyword if words.contains(&self.spelling()) => true,
            _ => self.sees_type(),
        }
    }
    /// Reads an attribute.
    pub fn attr(&mut self) -> Checked<Attr> {
        self.attr_of(None)
    }
    /// Reads an attribute whose type is known, so that the text doesn't have it.
    pub fn attr_of(&mut self, ty: Option<Type>) -> Checked<Attr> {
        self.nested(|r| r.attr_inner(ty))
    }
    fn attr_inner(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let cx = self.cx;
        match self.token.kind {
            Kind::Integer => self.int_or_hex(ty, false),
            Kind::Float => self.float(ty, false),
            Kind::Mark("-") => {
                self.advance();
                match self.token.kind {
                    Kind::Integer => self.int_or_hex(ty, true),
                    Kind::Float => self.float(ty, true),
                    _ => self.wrong_token("expected constant integer or floating point value"),
                }
            }
            Kind::String => {
                let text = cx.str(&string_value(self.spelling()));
                self.advance();
                let ty = if ty.is_none() && self.accept(":") { Some(self.ty()?) } else { ty };
                let ty = ty.filter(|&ty| ty != Type::NONE);
                Ok(cx.attr(AttrData::String { text, ty }))
            }
            Kind::At => self.symbol_ref(),
            Kind::Hash => self.extended_attr(ty),
            Kind::Mark("[") => {
                self.advance();
                let mut items = Vec::new();
                self.list_until("]", true, |r| r.attr().map(|item| items.push(item)))?;
                Ok(cx.array(&items))
            }
            Kind::Mark("{") => self.dict().map(|entries| cx.dict(entries)),
            Kind::Keyword => self.keyword_attr(ty),
            _ => self.type_attr(),
        }
    }
    fn keyword_attr(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let cx = self.cx;
        let simple = match self.spelling() {
            "true" => Attr::TRUE,
            "false" => Attr::FALSE,
            "unit" => Attr::UNIT,
            "dense" => return self.dense(ty),
            "sparse" => return self.sparse(ty),
            "dense_resource" => return self.resource(ty),
            "array" => return self.dense_array(),
            "strided" => return self.strided(),
            "distinct" => return self.distinct(ty),
            "affine_map" => {
                self.advance();
                self.expect("<", "expected '<' in affine map")?;
                let map = self.affine_map()?;
                self.expect(">", "expected '>' in affine map")?;
                return Ok(cx.map_attr(map));
            }
            "affine_set" => {
                self.advance();
                self.expect("<", "expected '<' in integer set")?;
                let set = self.integer_set()?;
                self.expect(">", "expected '>' in integer set")?;
                return Ok(cx.attr(AttrData::Set(set)));
            }
            "loc" => {
                self.advance();
                self.expect("(", "expected '(' in inline location")?;
                let loc = self.location()?;
                self.expect(")", "expected ')' in inline location")?;
                return Ok(loc);
            }
            _ => return self.type_attr(),
        };
        self.advance();
        Ok(simple)
    }
    fn type_attr(&mut self) -> Checked<Attr> {
        if !self.sees_type() {
            return self.wrong_token("expected attribute value");
        }
        let ty = self.ty()?;
        Ok(self.cx.type_attr(ty))
    }
    fn symbol_ref(&mut self) -> Checked<Attr> {
        let root = self.symbol_name();
        let mut nested = Vec::new();
        while self.sees(":") {
            let colon = self.token.start;
            self.advance();
            if !self.accept(":") {
                // The colon belongs to what comes after, if anything does.
                let is_end = matches!(self.token.kind, Kind::End | Kind::Error);
                self.go_to(if is_end { self.token.start } else { colon });
                break;
            }
            if self.token.kind != Kind::At {
                return self.fail("expected nested symbol reference identifier");
            }
            nested.push(self.symbol_name());
        }
        Ok(self.cx.attr(AttrData::Symbol { root, nested: nested.into() }))
    }
    /// Reads the `@name` that is next.
    pub(super) fn symbol_name(&mut self) -> Str {
        let spelling = self.spelling();
        let name = match spelling.strip_prefix('@') {
            Some(name) if !name.starts_with('"') => self.cx.str(name),
            _ => self.cx.str(&string_value(spelling)),
        };
        self.advance();
        name
    }
    /// Reads `{name = value, name}`.
    pub fn dict(&mut self) -> Checked<Vec<(Str, Attr)>> {
        let (mut entries, mut seen) = (Vec::new(), FxHashSet::default());
        self.list_in(Brackets::Curly, " in attribute dictionary", |r| {
            let name = match r.token.kind {
                Kind::String => string_value(r.spelling()),
                _ if r.sees_word() => r.spelling().to_owned(),
                _ => return r.wrong_token("expected attribute name"),
            };
            if name.is_empty() {
                return r.fail("expected valid attribute name");
            }
            let key = r.cx.str(&name);
            if !seen.insert(key) {
                return r.fail(format!("duplicate key '{name}' in dictionary attribute"));
            }
            r.advance();
            let value = if r.accept("=") { r.attr()? } else { Attr::UNIT };
            entries.push((key, value));
            Ok(())
        })?;
        Ok(entries)
    }
    fn float(&mut self, ty: Option<Type>, negative: bool) -> Checked<Attr> {
        let Some(value) = float_value(self.spelling()) else {
            return self.fail("floating point value too large for attribute");
        };
        self.advance();
        let ty = match ty {
            Some(ty) => ty,
            None if self.accept(":") => self.ty()?,
            None => Type::F64,
        };
        let TypeData::Float(kind) = *self.cx.type_data(ty) else {
            return self.fail("floating point value not valid for specified type");
        };
        let value = Float::from_f64(kind, if negative { -value } else { value });
        Ok(self.cx.float_attr(ty, value))
    }
    fn int_or_hex(&mut self, ty: Option<Type>, negative: bool) -> Checked<Attr> {
        let token = self.token;
        let spelling = self.spelling();
        self.advance();
        let ty = match ty {
            Some(ty) => ty,
            None if self.accept(":") => self.ty()?,
            None => Type::I64,
        };
        let cx = self.cx;
        let sign = match cx.type_data(ty) {
            TypeData::Float(kind) => {
                let value = self.float_from_hex(token, *kind, negative)?;
                return Ok(cx.float_attr(ty, value));
            }
            TypeData::Integer { sign, .. } => *sign,
            TypeData::Index => Sign::None,
            _ => {
                let message = "integer literal not valid for specified type";
                return self.fail_at(token.start, message);
            }
        };
        if negative && sign == Sign::Unsigned {
            let message = "negative integer literal not valid for unsigned integer type";
            return self.fail_at(token.start, message);
        }
        match int_value(cx, ty, negative, spelling) {
            Some(value) => Ok(cx.int_attr(ty, value)),
            None => self.fail_at(token.start, "integer constant out of range for attribute"),
        }
    }
    /// Reads a float of a kind: `1.5`, `-2.0`, or its bits as `0x7FC00000`.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn float_of(&mut self, kind: FloatKind) -> Checked<Float> {
        let negative = self.accept("-");
        let value = self.float_from_token(self.token, kind, negative)?;
        self.advance();
        Ok(value)
    }
    /// The number that a token of a list is, as a float of a kind.
    pub(super) fn float_from_token(
        &self,
        token: Token,
        kind: FloatKind,
        negative: bool,
    ) -> Checked<Float> {
        match token.kind {
            Kind::Float => {
                let Some(value) = float_value(&self.lexer.text[token.start..token.end]) else {
                    return self.fail_at(token.start, "floating point value too large");
                };
                let value = Float::from_f64(FloatKind::F64, if negative { -value } else { value });
                Ok(value.convert(kind, Round::NearestTiesToEven).0)
            }
            Kind::Integer => self.float_from_hex(token, kind, negative),
            _ => self.fail_at(token.start, "expected floating point literal"),
        }
    }
    fn float_from_hex(&self, token: Token, kind: FloatKind, negative: bool) -> Checked<Float> {
        let spelling = &self.lexer.text[token.start..token.end];
        if !spelling.starts_with("0x") {
            let message = "unexpected decimal integer literal for a floating point value";
            let note = "add a trailing dot to make the literal a float";
            let error = self.error_at(token.start, message);
            return Err(error.note(self.loc_at(token.start), note));
        }
        if negative {
            let message = "hexadecimal float literal should not have a leading minus";
            return self.fail_at(token.start, message);
        }
        match Int::parse(spelling).filter(|value| value.bits() <= u64::from(kind.bits())) {
            Some(value) => {
                let bits = Int::from_big(kind.bits(), &value.into()).low_u128();
                Ok(Float::from_bits(kind, bits))
            }
            None => self.fail_at(token.start, "hexadecimal float constant out of range for type"),
        }
    }
    fn strided(&mut self) -> Checked<Attr> {
        self.advance();
        self.expect("<", "expected '<' after 'strided'")?;
        self.literal("[")?;
        let mut strides = Vec::new();
        if !self.sees("]") {
            self.list(|r| r.stride().map(|stride| strides.push(stride)))?;
        }
        self.literal("]")?;
        let mut offset = 0;
        if !self.accept(">") {
            self.literal(",")?;
            self.expect("offset", "expected 'offset' after comma")?;
            self.expect(":", "expected ':' after 'offset'")?;
            offset = self.stride()?;
            self.literal(">")?;
        }
        Ok(self.cx.attr(AttrData::Strided { offset, strides: strides.into() }))
    }
    fn stride(&mut self) -> Checked<i64> {
        if self.accept("?") {
            return Ok(DYNAMIC);
        }
        let at = self.token.start;
        let negative = self.accept("-");
        let value = (self.token.kind == Kind::Integer).then(|| self.spelling());
        match value.and_then(u64_value).and_then(|value| i64::try_from(value).ok()) {
            Some(value) => {
                self.advance();
                Ok(if negative { -value } else { value })
            }
            None => self.fail_at(at, "expected a 64-bit signed integer or '?'"),
        }
    }
    fn distinct(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let at = self.token.start;
        self.advance();
        self.expect("[", "expected '[' after 'distinct'")?;
        let number = self.expect_kind(Kind::Integer, "expected distinct ID")?;
        let Some(number) = u64_value(number) else {
            return self.fail("expected an unsigned 64-bit integer");
        };
        self.expect("]", "expected ']' to close distinct ID")?;
        self.expect("<", "expected '<' after distinct ID")?;
        let mut value = Attr::UNIT;
        if !self.accept(">") {
            value = self.attr_of(ty).map_err(|mut error| {
                error.more.push(*self.error_at(self.here(), "expected attribute"));
                error
            })?;
            self.expect(">", "expected '>' to close distinct attribute")?;
        }
        let cx = self.cx;
        let attr = *self.distinct.entry(number).or_insert_with(|| cx.distinct(value));
        match cx.attr_data(attr) {
            AttrData::Distinct { value: before, .. } if *before != value => {
                let shown = cx.show_attr(*before);
                let message =
                    format!("referenced attribute does not match previous definition: {shown}");
                self.fail_at(at, message)
            }
            _ => Ok(attr),
        }
    }

    // ---- Locations ------------------------------------------------------------------------------

    /// Reads what is inside `loc(...)`.
    pub(super) fn location(&mut self) -> Checked<Attr> {
        self.nested(Self::location_inner)
    }
    fn location_inner(&mut self) -> Checked<Attr> {
        let cx = self.cx;
        if self.token.kind == Kind::Hash {
            let attr = self.extended_attr(None)?;
            if cx.location(attr).is_none() {
                let shown = cx.show_attr(attr);
                return self.fail(format!("expected location attribute, but got{shown}"));
            }
            return Ok(attr);
        }
        if self.token.kind == Kind::String {
            return self.name_or_file();
        }
        if self.token.kind != Kind::Word {
            return self.wrong_token("expected location instance");
        }
        match self.spelling() {
            "unknown" => {
                self.advance();
                Ok(Attr::UNKNOWN)
            }
            "callsite" => {
                self.advance();
                self.expect("(", "expected '(' in callsite location")?;
                let callee = self.location()?;
                self.expect("at", "expected 'at' in callsite location")?;
                let caller = self.location()?;
                self.expect(")", "expected ')' in callsite location")?;
                Ok(cx.attr(AttrData::Location(Location::CallSite { callee, caller })))
            }
            "fused" => {
                self.advance();
                let mut metadata = None;
                if self.accept("<") {
                    metadata = Some(self.attr()?);
                    self.expect(">", "expected '>' after fused location metadata")?;
                }
                let mut parts = Vec::new();
                self.list_in(Brackets::Square, " in fused location", |r| {
                    r.location().map(|part| parts.push(part))
                })?;
                Ok(cx.fused(&parts, metadata))
            }
            _ => self.wrong_token("expected location instance"),
        }
    }
    fn name_or_file(&mut self) -> Checked<Attr> {
        let cx = self.cx;
        let name = cx.str(&string_value(self.spelling()));
        self.advance();
        let file = |start, end| cx.attr(AttrData::Location(Location::File { name, start, end }));
        if !self.accept(":") {
            let mut child = Attr::UNKNOWN;
            if self.accept("(") {
                child = self.location()?;
                self.expect(")", "expected ')' after child location of NameLoc")?;
            }
            return Ok(cx.attr(AttrData::Location(Location::Name { name, child })));
        }
        let line = self.position("line")?;
        if !self.accept(":") {
            return Ok(file((line, 0), (line, 0)));
        }
        let column = self.position("column")?;
        if !self.accept("to") {
            return Ok(file((line, column), (line, column)));
        }
        let end_line = if self.token.kind == Kind::Integer { self.position("line")? } else { line };
        let message = "expected either integer or `:` post `to` in FileLineColRange";
        self.expect(":", message)?;
        let end_column = self.position("column")?;
        Ok(file((line, column), (end_line, end_column)))
    }
    fn position(&mut self, what: &str) -> Checked<u32> {
        let number = (self.token.kind == Kind::Integer).then(|| self.spelling());
        let number = number.and_then(u64_value).and_then(|number| u32::try_from(number).ok());
        let Some(number) = number else {
            let message = format!("expected integer {what} number in FileLineColRange");
            return self.wrong_token(message);
        };
        self.advance();
        Ok(number)
    }
}

/// The widest integer type that MLIR allows.
const MAX_INT_WIDTH: u32 = (1 << 24) - 1;

/// A name after `#` or `!`. `at` is where errors point, `body` where the text of the dialect begins.
enum Symbol<'a> {
    Alias(&'a str),
    Dialect { dialect: &'a str, text: &'a str, at: usize, body: usize },
}

/// Where a comment begins in a line, if it has one.
/// The name of a type or attribute at the start of what follows the dialect.
fn symbol_name(text: &str) -> &str {
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$');
    text.split(|c| !is_name(c)).next().unwrap_or_default()
}

fn comment_start(line: &str) -> Option<usize> {
    let (mut in_string, mut escaped) = (false, false);
    let bytes = line.as_bytes();
    for (at, &byte) in bytes.iter().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(at + 1) == Some(&b'/') => return Some(at),
            _ => {}
        }
    }
    None
}

pub(super) fn is_dialect_type(cx: &Context, ty: Type) -> bool {
    matches!(cx.type_data(ty), TypeData::Dialect { .. })
}

fn fits_in_memref(element: &TypeData) -> bool {
    !matches!(
        element,
        TypeData::None
            | TypeData::Token
            | TypeData::Function { .. }
            | TypeData::Tuple(_)
            | TypeData::Tensor { .. }
            | TypeData::UnrankedTensor { .. }
            | TypeData::Opaque { .. }
    )
}

fn is_memory_space(attr: &AttrData) -> bool {
    matches!(
        attr,
        AttrData::Integer { .. }
            | AttrData::String { .. }
            | AttrData::Dict(_)
            | AttrData::Dialect { .. }
    )
}

fn is_default_space(cx: &Context, space: Attr) -> bool {
    cx.as_int(space).is_some_and(Int::is_zero)
}

/// `1, 2`, for messages.
pub(super) fn sizes(shape: &[i64]) -> String {
    shape.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

/// The value of an integer token, if it isn't too large.
pub(super) fn u64_value(spelling: &str) -> Option<u64> {
    Int::parse(spelling)?.try_into().ok()
}

/// The value of a float token. `None` if it is too large, or so small that digits are lost.
fn float_value(spelling: &str) -> Option<f64> {
    let value: f64 = spelling.parse().ok()?;
    let digits = spelling.split(['e', 'E']).next().unwrap_or("");
    let is_zero = !digits.contains(|c: char| matches!(c, '1'..='9'));
    (value.is_normal() || (value == 0.0 && is_zero)).then_some(value)
}

/// The value of an integer token as a type has it. `None` if it doesn't fit.
pub(super) fn int_value(cx: &Context, ty: Type, negative: bool, spelling: &str) -> Option<Int> {
    let width = cx.width(ty)?;
    let digits = Int::parse(spelling).filter(|digits| digits.bits() <= u64::from(width))?;
    let value = Int::from_big(width, &digits.into());
    let value = if negative { value.neg() } else { value };
    let keeps_sign = match cx.type_data(ty) {
        _ if negative => width > 0 && value.is_negative(),
        TypeData::Index | TypeData::Integer { sign: Sign::Signed, .. } => !value.is_negative(),
        _ => true,
    };
    keeps_sign.then_some(value)
}

impl Context {
    /// `loc(fused[...])`. Equal parts are kept once, and unknown ones not at all.
    pub fn fused(&self, parts: &[Attr], metadata: Option<Attr>) -> Attr {
        let mut kept = Vec::new();
        let mut add = |part: Attr| {
            if part != Attr::UNKNOWN && !kept.contains(&part) {
                kept.push(part);
            }
        };
        for &part in parts {
            match self.location(part) {
                Some(Location::Fused { parts, metadata: inner }) if *inner == metadata => {
                    parts.iter().copied().for_each(&mut add);
                }
                _ => add(part),
            }
        }
        match (&kept[..], metadata) {
            ([], None) => return Attr::UNKNOWN,
            (&[one], None) => return one,
            ([], Some(_)) => kept.push(Attr::UNKNOWN),
            _ => {}
        }
        self.attr(AttrData::Location(Location::Fused { parts: kept.into(), metadata }))
    }
    /// A source given as bytes, which don't have to be UTF-8.
    pub fn add_source_bytes(&self, name: &str, bytes: &[u8]) -> u32 {
        self.add_source(name, &bytes_to_text(bytes))
    }
}
