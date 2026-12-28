//! Computing with constants: single numbers, or all elements of a vector or tensor.
//!
//! When there is a result follows `mlir/include/mlir/Dialect/CommonFolders.h` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::data::{Attr, AttrData, DYNAMIC, Type, TypeData};
use forklift_ir::float::{Float, FloatKind};
use forklift_ir::int::Int;
use forklift_ub::is_poison;

/// What constants are made of: whole numbers or floating-point numbers.
pub trait Number: Clone {
    /// The number in an attribute that holds a single one.
    fn single(cx: &Context, attr: Attr) -> Option<Self>;
    /// The number that an element of a `dense` attribute holds, if its type is right.
    fn element(form: &TypeData, bytes: &[u8]) -> Option<Self>;
    /// Itself as an element.
    fn bytes(&self) -> Vec<u8>;
    /// Itself as an attribute.
    fn attr(self, cx: &Context, ty: Type) -> Attr;
}

impl Number for Int {
    fn single(cx: &Context, attr: Attr) -> Option<Self> {
        cx.as_int(attr).cloned()
    }
    fn element(form: &TypeData, bytes: &[u8]) -> Option<Self> {
        match form {
            TypeData::Integer { width, .. } => Some(Self::from_bytes(*width, bytes)),
            TypeData::Index => Some(Self::from_bytes(64, bytes)),
            _ => None,
        }
    }
    fn bytes(&self) -> Vec<u8> {
        self.to_bytes()
    }
    fn attr(self, cx: &Context, ty: Type) -> Attr {
        cx.int_attr(ty, self)
    }
}

impl Number for Float {
    fn single(cx: &Context, attr: Attr) -> Option<Self> {
        cx.as_float(attr)
    }
    fn element(form: &TypeData, bytes: &[u8]) -> Option<Self> {
        let TypeData::Float(kind) = form else { return None };
        Some(Self::from_bits(*kind, Int::from_bytes(kind.bits(), bytes).low_u128()))
    }
    fn bytes(&self) -> Vec<u8> {
        Int::from_u128(self.kind().bits(), self.bits()).to_bytes()
    }
    fn attr(self, cx: &Context, ty: Type) -> Attr {
        cx.float_attr(ty, self)
    }
}

/// The numbers in a constant, and its type. If all elements are equal, there is only one.
fn read<N: Number>(cx: &Context, attr: Attr) -> Option<(Type, Vec<N>)> {
    let AttrData::Dense { ty, bytes } = cx.attr_data(attr) else {
        return Some((cx.attr_type(attr)?, vec![N::single(cx, attr)?]));
    };
    let element = cx.scalar_type(*ty);
    let (form, size) = (cx.type_data(element), cx.element_size(element)?.max(1));
    let all: Option<Vec<N>> = bytes.chunks(size).map(|one| N::element(form, one)).collect();
    Some((*ty, all?))
}

/// Whether there are constants of a type: for a tensor, all sizes have to be known.
fn is_static(cx: &Context, ty: Type) -> bool {
    let is_scalar = cx.element_type(ty).is_none();
    is_scalar || cx.shape(ty).is_some_and(|shape| !shape.contains(&DYNAMIC))
}

/// A constant of a type from its elements, or from the one that all are.
fn make<N: Number>(cx: &Context, ty: Type, mut all: Vec<N>) -> Option<Attr> {
    if cx.element_type(ty).is_none() {
        return Some(all.pop()?.attr(cx, ty));
    }
    is_static(cx, ty).then(|| cx.dense(ty, all.iter().flat_map(Number::bytes).collect()))
}

/// The number that a constant is, or that each of its elements is.
pub fn one<N: Number>(cx: &Context, attr: Option<Attr>) -> Option<N> {
    let attr = attr?;
    if let AttrData::Dense { ty, bytes } = cx.attr_data(attr) {
        // Don't read all if they differ.
        let size = cx.element_size(cx.scalar_type(*ty))?;
        if bytes.len() != size {
            return None;
        }
    }
    read(cx, attr)?.1.pop()
}

/// A constant of a type with this number everywhere.
pub fn fill<N: Number>(cx: &Context, ty: Type, number: N) -> Option<Attr> {
    make(cx, ty, vec![number])
}

/// The constant 0 of a type.
pub fn zero(cx: &Context, ty: Type) -> Option<Attr> {
    match cx.type_data(cx.scalar_type(ty)) {
        // This format has no zero.
        TypeData::Float(FloatKind::F8E8M0FNU) => None,
        TypeData::Float(kind) => fill(cx, ty, Float::from_bits(*kind, 0)),
        _ => whole(cx, ty, 0),
    }
}

/// A constant with a whole number everywhere.
pub fn whole(cx: &Context, ty: Type, value: i64) -> Option<Attr> {
    let element = cx.scalar_type(ty);
    match cx.type_data(element) {
        TypeData::Integer { .. } | TypeData::Index => {
            fill(cx, ty, Int::new(cx.width(element)?, value))
        }
        _ => None,
    }
}

/// Computes each element from that of a constant. No result if one of them has none.
pub fn unary<N: Number, R: Number>(
    cx: &Context,
    operand: Option<Attr>,
    result: Type,
    compute: impl FnMut(&N) -> Option<R>,
) -> Option<Attr> {
    let operand = operand?;
    if is_poison(cx, operand) {
        return Some(operand);
    }
    if !is_static(cx, result) {
        return None;
    }
    let all: Option<Vec<R>> = read(cx, operand)?.1.iter().map(compute).collect();
    make(cx, result, all?)
}

/// Computes each element from those of two constants of one type. No result if one of them has none.
pub fn binary<N: Number, R: Number>(
    cx: &Context,
    operands: [Option<Attr>; 2],
    result: Type,
    mut compute: impl FnMut(&N, &N) -> Option<R>,
) -> Option<Attr> {
    // Poison is enough, whatever the other one is.
    if let Some(poison) = operands.into_iter().flatten().find(|&attr| is_poison(cx, attr)) {
        return Some(poison);
    }
    let ((a_type, a), (b_type, b)) = (read(cx, operands[0]?)?, read(cx, operands[1]?)?);
    if a_type != b_type || !is_static(cx, result) {
        return None;
    }
    let count = if a.len() == 1 { b.len() } else { a.len() };
    let at = |all: &[N], at: usize| if all.len() == 1 { all[0].clone() } else { all[at].clone() };
    let all: Option<Vec<R>> = (0..count).map(|i| compute(&at(&a, i), &at(&b, i))).collect();
    make(cx, result, all?)
}
