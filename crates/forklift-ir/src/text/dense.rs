//! Reads the attributes that hold many numbers: `dense`, `sparse`, `array` and `dense_resource`.
//!
//! This follows `TensorLiteralParser` and what is around it in
//! `mlir/lib/AsmParser/AttributeParser.cpp` of LLVM 23.1.4.

use super::lex::{Kind, Token, hex_string, string_value};
use super::print::{element_count, element_size, stored_as};
use super::read::{Brackets, Reader, int_value, sizes};
use crate::context::Context;
use crate::data::{Attr, AttrData, DYNAMIC, Sign, Str, Type, TypeData};
use crate::float::{Float, FloatKind, Round};
use crate::int::Int;
use crate::location::Checked;

/// The elements as they stand in the text, before their type is known.
#[derive(Default)]
struct Literal {
    /// The sizes that the brackets show. None for a single element.
    shape: Vec<i64>,
    /// Each number, and whether a minus is before it.
    tokens: Vec<(bool, Token)>,
    /// All elements in one hexadecimal text.
    hex: Option<Token>,
}

impl<'a> Reader<'a> {
    fn token_text(&self, token: Token) -> &'a str {
        &self.cx.source(self.source).text[token.start..token.end]
    }

    pub(super) fn dense(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let at = self.token.start;
        self.advance();
        self.dense_from(at, ty)
    }
    /// Reads what follows `dense`. If the type is known, the text doesn't have it.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn dense_elements(&mut self, ty: Option<Type>) -> Checked<Attr> {
        self.dense_from(self.token.start, ty)
    }
    fn dense_from(&mut self, at: usize, ty: Option<Type>) -> Checked<Attr> {
        self.expect("<", "expected '<' after 'dense'")?;
        // `(` begins a complex number here, not a type.
        if self.sees_type() && !self.sees("(") {
            return self.typed_elements(at);
        }
        let mut literal = Literal::default();
        if !self.accept(">") {
            literal = self.elements_text(true)?;
            self.literal(">")?;
        }
        let ty = self.elements_type(at, ty)?;
        self.dense_of(&literal, at, ty)
    }
    /// Reads the rest of `dense<tensor<2xi32> : [1 : i32, 2 : i32]>`.
    fn typed_elements(&mut self, start: usize) -> Checked<Attr> {
        let (cx, at) = (self.cx, self.token.start);
        let ty = self.ty()?;
        if cx.element_type(ty).is_none() {
            return self.fail_at(at, "expected a shaped type for dense elements");
        }
        let Some(shape) = cx.shape(ty).filter(|shape| !shape.contains(&DYNAMIC)) else {
            return self.fail_at(at, "dense elements type must have static shape");
        };
        let element = cx.scalar_type(ty);
        if element_size(cx, element).is_none() {
            let message = "element type must implement DenseElementTypeInterface for type-first \
                           dense syntax";
            return self.fail_at(at, message);
        }
        self.expect(":", "expected ':' after type in dense attribute")?;
        let mut bytes = Vec::new();
        if !self.sees("[") {
            self.typed_element(element, &mut bytes)?;
        } else if shape.is_empty() {
            return self.fail_at(start, "expected single element for scalar type, got list");
        } else {
            self.typed_list(element, shape, &mut bytes)?;
        }
        self.expect(">", "expected '>' to close dense attribute")?;
        Ok(cx.dense(ty, bytes))
    }
    fn typed_list(&mut self, element: Type, shape: &[i64], bytes: &mut Vec<u8>) -> Checked {
        let [size, inner @ ..] = shape else { return self.typed_element(element, bytes) };
        let mut count = 0;
        self.nested(|r| {
            r.list_in(Brackets::Square, "", |r| {
                count += 1;
                r.typed_list(element, inner, bytes)
            })
        })?;
        if count == *size {
            return Ok(());
        }
        self.fail(format!("expected {size} elements in dimension, got {count}"))
    }
    fn typed_element(&mut self, element: Type, bytes: &mut Vec<u8>) -> Checked {
        let attr = self.attr()?;
        let Some(one) = attr_bytes(self.cx, element, attr) else {
            return self.fail("incompatible attribute for element type");
        };
        bytes.extend(one);
        Ok(())
    }
    /// The type of an attribute with elements, which is after it if it wasn't known before.
    fn elements_type(&mut self, at: usize, ty: Option<Type>) -> Checked<Type> {
        let ty = match ty {
            Some(ty) => ty,
            None => {
                self.literal(":")?;
                self.ty()?
            }
        };
        if self.cx.element_type(ty).is_none() {
            return self.fail_at(at, "elements literal must be a shaped type");
        }
        if self.cx.shape(ty).is_none_or(|shape| shape.contains(&DYNAMIC)) {
            return self.fail_at(at, "elements literal type must have static shape");
        }
        Ok(ty)
    }
    fn elements_text(&mut self, allow_hex: bool) -> Checked<Literal> {
        let mut literal = Literal::default();
        if allow_hex && self.token.kind == Kind::String {
            literal.hex = Some(self.token);
            self.advance();
        } else if self.sees("[") {
            literal.shape = self.literal_list(&mut literal)?;
        } else {
            self.literal_element(&mut literal)?;
        }
        Ok(literal)
    }
    fn literal_element(&mut self, literal: &mut Literal) -> Checked {
        if self.accept("(") {
            return self.nested(|r| {
                r.literal_element(literal)?;
                r.expect(",", "expected ',' between complex elements")?;
                r.literal_element(literal)?;
                r.expect(")", "expected ')' after complex elements")
            });
        }
        let negative = self.accept("-");
        let is_number = matches!(self.token.kind, Kind::Integer | Kind::Float);
        if negative && !is_number {
            return self.fail("expected integer or floating point literal");
        }
        let is_bool = self.sees("true") || self.sees("false");
        if !is_number && !is_bool && self.token.kind != Kind::String {
            return self.fail("expected element literal of primitive type");
        }
        literal.tokens.push((negative, self.token));
        self.advance();
        Ok(())
    }
    /// Reads `[...]` and gives its sizes.
    fn literal_list(&mut self, literal: &mut Literal) -> Checked<Vec<i64>> {
        self.enter()?;
        let (mut count, mut inner) = (0, None);
        self.list_in(Brackets::Square, "", |r| {
            let shape = r.literal_item(literal)?;
            count += 1;
            if *inner.get_or_insert_with(|| shape.clone()) == shape {
                return Ok(());
            }
            r.fail("tensor literal is invalid; ranks are not consistent between elements")
        })?;
        self.leave();
        let mut shape = vec![count];
        shape.extend(inner.unwrap_or_default());
        Ok(shape)
    }
    fn literal_item(&mut self, literal: &mut Literal) -> Checked<Vec<i64>> {
        if self.sees("[") {
            return self.literal_list(literal);
        }
        self.literal_element(literal).map(|()| Vec::new())
    }
    /// Checks that a literal has as many elements as its type says.
    fn check_literal(&self, literal: &Literal, at: usize, ty: Type) -> Checked {
        let cx = self.cx;
        let shape = cx.shape(ty).unwrap_or(&[]);
        if !literal.shape.is_empty() && literal.shape != shape {
            let (got, want) = (sizes(&literal.shape), sizes(shape));
            let message = format!(
                "inferred shape of elements literal ([{got}]) does not match type ([{want}])"
            );
            return self.fail_at(at, message);
        }
        if literal.hex.is_none() && literal.tokens.is_empty() && element_count(cx, ty) > 0 {
            let shown = cx.quoted(ty);
            let message = format!("parsed zero elements, but type ({shown}) expected at least 1");
            return self.fail_at(at, message);
        }
        Ok(())
    }
    /// Checks that a literal of complex numbers has two parts for each.
    fn check_parts(&self, literal: &Literal, at: usize, ty: Type) -> Checked {
        let count = element_count(self.cx, ty);
        let splat = literal.shape.is_empty() && count > 0;
        let wanted = if splat { 2 } else { count.saturating_mul(2) };
        let found = literal.tokens.len();
        if found == wanted || !splat && literal.shape.is_empty() {
            return Ok(());
        }
        let shown = self.cx.quoted(if splat { self.cx.scalar_type(ty) } else { ty });
        let message =
            format!("parsed {found} elements, but type ({shown}) expected {wanted} elements");
        self.fail_at(at, message)
    }
    fn dense_of(&self, literal: &Literal, at: usize, ty: Type) -> Checked<Attr> {
        let cx = self.cx;
        let element = cx.scalar_type(ty);
        // Without a type before them, only numbers can be elements.
        let size = element_size(cx, element).filter(|_| stored_as(cx, element).is_none());
        if let (Some(hex), Some(size)) = (literal.hex, size) {
            return self.dense_from_hex(hex, at, ty, size);
        }
        self.check_literal(literal, at, ty)?;
        let Some(size) = size else { return self.dense_strings(literal, at, ty) };
        let mut part = element;
        if let TypeData::Complex(inner) = cx.type_data(element) {
            part = *inner;
            self.check_parts(literal, at, ty)?;
        }
        let mut bytes = Vec::with_capacity(literal.tokens.len() * size);
        for &(negative, token) in &literal.tokens {
            bytes.extend(self.element_bytes(part, negative, token)?);
        }
        Ok(cx.dense(ty, bytes))
    }
    fn element_bytes(&self, ty: Type, negative: bool, token: Token) -> Checked<Vec<u8>> {
        let cx = self.cx;
        let at = token.start;
        if let TypeData::Float(kind) = cx.type_data(ty) {
            let value = self.float_from_token(token, *kind, negative)?;
            return Ok(Int::from_u128(kind.bits(), value.bits()).to_bytes());
        }
        let text = self.token_text(token);
        let (is_bool, unsigned) = match cx.type_data(ty) {
            TypeData::Integer { width, sign } => (*width == 1, *sign == Sign::Unsigned),
            _ => (false, false),
        };
        if negative && unsigned {
            let message = "expected unsigned integer elements, but parsed negative value";
            return self.fail_at(at, message);
        }
        match token.kind {
            Kind::Float => self.fail_at(at, "expected integer elements, but parsed floating-point"),
            Kind::Integer => match int_value(cx, ty, negative, text) {
                Some(value) => Ok(value.to_bytes()),
                None => self.fail_at(at, "integer constant out of range for type"),
            },
            Kind::Keyword if is_bool => Ok(vec![u8::from(text == "true")]),
            Kind::Keyword => self.fail_at(at, "expected i1 type for 'true' or 'false' values"),
            _ => self.fail_at(at, "expected integer elements, but parsed a string"),
        }
    }
    fn dense_strings(&self, literal: &Literal, at: usize, ty: Type) -> Checked<Attr> {
        let mut texts = Vec::new();
        for token in literal.tokens.iter().map(|one| one.1).chain(literal.hex) {
            let text = self.token_text(token);
            if token.kind != Kind::String {
                return self.fail_at(at, format!("expected string token, got {text}"));
            }
            texts.push(self.cx.str(&string_value(text)));
        }
        Ok(self.cx.dense_strings(ty, texts))
    }
    fn dense_from_hex(&self, hex: Token, at: usize, ty: Type, size: usize) -> Checked<Attr> {
        let Some(bytes) = hex_string(self.token_text(hex)) else {
            let message = "expected string containing hex digits starting with `0x`";
            return self.fail_at(hex.start, message);
        };
        let whole = element_count(self.cx, ty).saturating_mul(size);
        if bytes.len() != size && bytes.len() != whole {
            let shown = self.cx.quoted(ty);
            let message = format!("elements hex data size is invalid for provided type: {shown}");
            return self.fail_at(at, message);
        }
        Ok(self.cx.dense(ty, bytes))
    }

    pub(super) fn dense_array(&mut self) -> Checked<Attr> {
        self.advance();
        self.expect("<", "expected '<' after 'array'")?;
        let at = self.token.start;
        let element = self.ty()?;
        let cx = self.cx;
        let (width, is_float) = match cx.type_data(element) {
            TypeData::Integer { width, .. } => (*width, false),
            TypeData::Float(kind) => (kind.bits(), true),
            _ => {
                let shown = cx.quoted(element);
                return self.fail_at(at, format!("expected integer or float type, got: {shown}"));
            }
        };
        if width != 1 && width % 8 != 0 {
            return self.fail_at(at, "element type bitwidth must be a multiple of 8");
        }
        let (mut bytes, mut count) = (Vec::new(), 0);
        if !self.accept(">") {
            self.expect(":", "expected ':' after dense array type")?;
            self.list(|r| {
                let one = if is_float { r.array_float(element) } else { r.array_int(element) };
                bytes.extend(one?);
                count += 1;
                Ok(())
            })?;
            self.expect(">", "expected '>' to close an array attribute")?;
        }
        Ok(cx.attr(AttrData::DenseArray { element, count, bytes: bytes.into() }))
    }
    /// Reads `[1, 2]` as an `array<...>` attribute.
    pub(super) fn numbers(&mut self, element: Type) -> Checked<Attr> {
        let (mut bytes, mut count) = (Vec::new(), 0);
        self.literal("[")?;
        if !self.accept("]") {
            let numbers = self.list(|r| {
                bytes.extend(r.number(element)?);
                count += 1;
                Ok(())
            });
            // After a wrong number, MLIR still says that the end is missing.
            let end = self.literal("]");
            numbers.map_err(|mut error| {
                error.more.extend(end.clone().err().map(|end| *end));
                error
            })?;
            end?;
        }
        Ok(self.cx.attr(AttrData::DenseArray { element, count, bytes: bytes.into() }))
    }
    /// Reads a number of a list whose type is known.
    fn number(&mut self, ty: Type) -> Checked<Vec<u8>> {
        if let TypeData::Float(kind) = *self.cx.type_data(ty) {
            let negative = self.accept("-");
            let value = self.float_from_token(self.token, FloatKind::F64, negative)?;
            self.advance();
            let (value, _) = value.convert(kind, Round::NearestTiesToEven);
            return Ok(Int::from_u128(kind.bits(), value.bits()).to_bytes());
        }
        let width = self.cx.width(ty).unwrap_or(64);
        let half = 1_i128 << (width - 1);
        let value = self.integer_in(if width == 1 { 0..=1 } else { -half..=half - 1 })?;
        Ok(Int::from_u128(width, value.cast_unsigned()).to_bytes())
    }
    fn array_float(&mut self, ty: Type) -> Checked<Vec<u8>> {
        let negative = self.accept("-");
        let TypeData::Float(kind) = *self.cx.type_data(ty) else { return Ok(Vec::new()) };
        let value = self.float_from_token(self.token, kind, negative)?;
        self.advance();
        Ok(Int::from_u128(kind.bits(), value.bits()).to_bytes())
    }
    fn array_int(&mut self, ty: Type) -> Checked<Vec<u8>> {
        let negative = self.accept("-");
        let is_bool = self.cx.width(ty) == Some(1);
        let text = self.spelling();
        if text == "true" || text == "false" {
            if !is_bool {
                return self.fail("expected i1 type for 'true' or 'false' values");
            }
            self.advance();
            return Ok(vec![u8::from(text == "true")]);
        }
        if self.token.kind != Kind::Integer {
            return self.fail("expected integer literal");
        }
        self.advance();
        if is_bool {
            return self.fail("expected 'true' or 'false' values for i1 type");
        }
        match int_value(self.cx, ty, negative, text) {
            Some(value) => Ok(value.to_bytes()),
            None => self.fail("integer constant out of range"),
        }
    }

    pub(super) fn sparse(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let at = self.token.start;
        let cx = self.cx;
        self.advance();
        self.expect("<", "Expected '<' after 'sparse'")?;
        if self.accept(">") {
            let ty = self.elements_type(at, ty)?;
            return Ok(empty_sparse(cx, ty));
        }
        let indices_at = self.token.start;
        let indices = self.elements_text(false)?;
        self.literal(",")?;
        let values_at = self.token.start;
        let values = self.elements_text(true)?;
        self.literal(">")?;
        let ty = self.elements_type(at, ty)?;
        let or =
            |shape: &[i64], other: Vec<i64>| if shape.is_empty() { other } else { shape.into() };
        let shape = or(&indices.shape, vec![1, rank(cx, ty)]);
        let values_type = tensor(cx, or(&values.shape, vec![shape[0]]), cx.scalar_type(ty));
        let indices = self.dense_of(&indices, indices_at, tensor(cx, shape, Type::I64))?;
        let values = self.dense_of(&values, values_at, values_type)?;
        match check_sparse(cx, ty, indices, values) {
            Err(message) => self.fail_at(at, message),
            Ok(()) => Ok(cx.attr(AttrData::Sparse { ty, indices, values })),
        }
    }

    pub(super) fn resource(&mut self, ty: Option<Type>) -> Checked<Attr> {
        let mut at = self.token.start;
        self.advance();
        self.expect("<", "expected '<' after 'dense_resource'")?;
        let key = match self.accept_word() {
            Some(word) => Some(word.to_owned()),
            None => self.accept_string(),
        };
        let Some(key) = key else {
            return self.fail("expected identifier key for 'resource' entry");
        };
        self.literal(">")?;
        let ty = match ty {
            Some(ty) => ty,
            None => {
                at = self.token.start;
                self.literal(":")?;
                self.ty()?
            }
        };
        if self.cx.element_type(ty).is_none() {
            return self.fail_at(at, "`dense_resource` expected a shaped type");
        }
        Ok(self.cx.attr(AttrData::Resource { ty, key: self.cx.str(&key) }))
    }
}

/// What a `dense` keeps for an element that is given as an attribute, if its type is right.
fn attr_bytes(cx: &Context, element: Type, attr: Attr) -> Option<Vec<u8>> {
    let element = stored_as(cx, element).unwrap_or(element);
    if let (AttrData::Array(parts), TypeData::Complex(part)) =
        (cx.attr_data(attr), cx.type_data(element))
    {
        let [real, imaginary] = parts[..] else { return None };
        return Some([attr_bytes(cx, *part, real)?, attr_bytes(cx, *part, imaginary)?].concat());
    }
    match cx.attr_data(attr) {
        AttrData::Integer { ty, value } if *ty == element => Some(value.to_bytes()),
        AttrData::Float { ty, bits } if *ty == element => {
            Some(Int::from_u128(cx.width(element)?, *bits).to_bytes())
        }
        _ => None,
    }
}

fn tensor(cx: &Context, shape: Vec<i64>, element: Type) -> Type {
    cx.ty(TypeData::Tensor { shape: shape.into(), element, encoding: None })
}

fn rank(cx: &Context, ty: Type) -> i64 {
    i64::try_from(cx.shape(ty).unwrap_or(&[]).len()).unwrap_or(i64::MAX)
}

/// `sparse<>`: all elements are zero.
fn empty_sparse(cx: &Context, ty: Type) -> Attr {
    let indices = cx.dense(tensor(cx, vec![0, rank(cx, ty)], Type::I64), Vec::new());
    let values = tensor(cx, vec![0], cx.scalar_type(ty));
    let values = match element_size(cx, cx.scalar_type(ty)) {
        Some(_) => cx.dense(values, Vec::new()),
        None => cx.dense_strings(values, Vec::new()),
    };
    cx.attr(AttrData::Sparse { ty, indices, values })
}

/// Checks that the indices and values of a `sparse` fit each other and the type.
fn check_sparse(cx: &Context, ty: Type, indices: Attr, values: Attr) -> Result<(), String> {
    let shape = cx.shape(ty).unwrap_or(&[]);
    let shape_of = |attr| cx.attr_type(attr).and_then(|ty| cx.shape(ty)).unwrap_or(&[]);
    let (indices_shape, values_shape) = (shape_of(indices), shape_of(values));
    if values_shape.len() != 1 {
        return Err("expected 1-d tensor for sparse element values".into());
    }
    let rank_fits = match indices_shape {
        [_, width] => usize::try_from(*width) == Ok(shape.len()),
        [_] => shape.len() == 1,
        _ => false,
    };
    if !rank_fits || indices_shape[0] != values_shape[0] {
        return Err(format!(
            "expected shape ([{}]); inferred shape of indices literal ([{}]); inferred shape of \
             values literal ([{}])",
            sizes(shape),
            sizes(indices_shape),
            sizes(values_shape)
        ));
    }
    let AttrData::Dense { bytes, .. } = cx.attr_data(indices) else { return Ok(()) };
    check_indices(cx, ty, bytes, indices_shape[0])
}

/// Checks that each index of a `sparse` is inside the shape.
fn check_indices(cx: &Context, ty: Type, bytes: &[u8], rows: i64) -> Result<(), String> {
    let shape = cx.shape(ty).unwrap_or(&[]);
    let all: Vec<_> =
        bytes.chunks(8).map(|chunk| Int::from_bytes(64, chunk).as_u64().unwrap_or(0)).collect();
    let splat = all.len() == 1;
    let rows = if splat { 1 } else { usize::try_from(rows).unwrap_or(0) };
    for row in 0..rows {
        let index = |at: usize| if splat { all[0] } else { all[row * shape.len() + at] };
        let index: Vec<_> = (0..shape.len()).map(index).collect();
        let inside = |(&at, &size): (&u64, &i64)| u64::try_from(size).is_ok_and(|size| at < size);
        if !index.iter().zip(shape).all(inside) {
            let index = index.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            return Err(format!(
                "sparse index #{row} is not contained within the value shape, with \
                 index=[{index}], and type={}",
                cx.quoted(ty)
            ));
        }
    }
    Ok(())
}

impl Context {
    /// `dense<...>` from the bytes of its elements. If all are equal, one is kept.
    pub fn dense(&self, ty: Type, mut bytes: Vec<u8>) -> Attr {
        let size = element_size(self, self.scalar_type(ty)).unwrap_or(1);
        if size > 0 && bytes.len() > size && bytes.chunks(size).all(|one| one == &bytes[..size]) {
            bytes.truncate(size);
        }
        self.attr(AttrData::Dense { ty, bytes: bytes.into() })
    }
    /// How many bytes an element of a `dense<...>` takes, if there can be one of this type.
    #[must_use]
    pub fn element_size(&self, element: Type) -> Option<usize> {
        element_size(self, element)
    }
    /// The elements of a `dense<...>` of numbers. If all are equal, there is only one.
    #[must_use]
    pub fn elements(&self, dense: Attr) -> Option<Vec<Attr>> {
        let AttrData::Dense { ty, bytes } = self.attr_data(dense) else { return None };
        let element = self.scalar_type(*ty);
        let element = stored_as(self, element).unwrap_or(element);
        let one = |bytes: &[u8]| match self.type_data(element) {
            TypeData::Float(kind) => {
                let bits = Int::from_bytes(kind.bits(), bytes).low_u128();
                Some(self.float_attr(element, Float::from_bits(*kind, bits)))
            }
            _ => Some(self.int_attr(element, Int::from_bytes(self.width(element)?, bytes))),
        };
        bytes.chunks(element_size(self, element)?.max(1)).map(one).collect()
    }
    /// `dense<["a", "b"]>`. If all are equal, one is kept.
    pub fn dense_strings(&self, ty: Type, mut texts: Vec<Str>) -> Attr {
        if texts.iter().all(|&text| text == texts[0]) {
            texts.truncate(1);
        }
        self.attr(AttrData::DenseStrings { ty, texts: texts.into() })
    }
}
