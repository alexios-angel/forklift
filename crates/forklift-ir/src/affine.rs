//! Affine expressions and maps, such as `(d0)[s0] -> (d0 + s0 * 2)`, and sets of constraints.
//!
//! The simplifications follow `mlir/lib/IR/AffineExpr.cpp` of LLVM 23.1.4, because what they do shows
//! in the printed text.

use std::fmt;
use std::sync::Arc;

/// An operation on two expressions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AffineOp {
    /// The sum.
    Add,
    /// The product.
    Mul,
    /// The rest of a division, never negative.
    Mod,
    /// A quotient rounded down.
    FloorDiv,
    /// A quotient rounded up.
    CeilDiv,
}

/// An affine expression.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AffineExpr {
    /// The dimension with this number.
    Dim(u32),
    /// The symbol with this number.
    Symbol(u32),
    /// A constant.
    Constant(i64),
    /// An operation on two others.
    Binary(AffineOp, Arc<(AffineExpr, AffineExpr)>),
}

use AffineExpr::{Binary, Constant, Dim, Symbol};
use AffineOp::{Add, CeilDiv, FloorDiv, Mod, Mul};

impl AffineExpr {
    fn raw(op: AffineOp, a: Self, b: Self) -> Self {
        Binary(op, Arc::new((a, b)))
    }
    /// Dimensions come before symbols, and each kind in order of its numbers.
    fn ordered(op: AffineOp, a: Self, b: Self) -> Self {
        let swap = match (&a, &b) {
            (Symbol(x), Symbol(y)) | (Dim(x), Dim(y)) => x >= y,
            (Symbol(_), Dim(_)) => true,
            _ => false,
        };
        if swap { Self::raw(op, b, a) } else { Self::raw(op, a, b) }
    }
    fn parts(&self, op: AffineOp) -> Option<(&Self, &Self)> {
        match self {
            Binary(kind, both) if *kind == op => Some((&both.0, &both.1)),
            _ => None,
        }
    }
    /// The value of a constant.
    #[must_use]
    pub fn constant(&self) -> Option<i64> {
        if let Constant(value) = self { Some(*value) } else { None }
    }
    /// Whether no dimension is used.
    #[must_use]
    pub fn is_symbolic_or_constant(&self) -> bool {
        match self {
            Dim(_) => false,
            Symbol(_) | Constant(_) => true,
            Binary(_, both) => both.0.is_symbolic_or_constant() && both.1.is_symbolic_or_constant(),
        }
    }
    /// Whether every product has a constant factor and every divisor is a positive constant.
    #[must_use]
    pub fn is_pure_affine(&self) -> bool {
        match self {
            Dim(_) | Symbol(_) | Constant(_) => true,
            Binary(op, both) => {
                let (a, b) = &**both;
                let constant = matches!(b, Constant(_)) || *op == Mul && matches!(a, Constant(_));
                a.is_pure_affine() && b.is_pure_affine() && (*op == Add || constant)
            }
        }
    }
    /// The largest number known to divide every value of the expression.
    fn divisor(&self) -> i64 {
        match self {
            Dim(_) | Symbol(_) => 1,
            Constant(value) => value.checked_abs().unwrap_or(1),
            Binary(op, both) => {
                let (a, b) = &**both;
                match op {
                    Mul => a.divisor().checked_mul(b.divisor()).unwrap_or(1),
                    Add | Mod => gcd(a.divisor(), b.divisor()),
                    FloorDiv | CeilDiv => match b.constant() {
                        Some(by) if by != 0 && a.divisor() % by == 0 => {
                            a.divisor().checked_div(by).and_then(i64::checked_abs).unwrap_or(1)
                        }
                        _ => 1,
                    },
                }
            }
        }
    }

    fn simple_add(&self, other: &Self) -> Option<Self> {
        if let (Constant(a), Constant(b)) = (self, other) {
            return a.checked_add(*b).map(Constant);
        }
        let symbols_first = self.is_symbolic_or_constant() && !other.is_symbolic_or_constant();
        if matches!(self, Constant(_)) || symbols_first {
            return Some(other.clone() + self.clone());
        }
        if other.constant() == Some(0) {
            return Some(self.clone());
        }
        if let (Some((a, Constant(b))), Constant(c)) = (self.parts(Add), other)
            && let Some(sum) = b.checked_add(*c)
        {
            return Some(a.clone() + Constant(sum));
        }
        let ((a, times_a), (b, times_b)) = (self.multiple(), other.multiple());
        if a == b
            && let Some(times) = times_a.checked_add(times_b)
        {
            return Some(a.clone() * Constant(times));
        }
        if let Some((a, last @ Constant(_))) = self.parts(Add) {
            return Some(a.clone() + other.clone() + last.clone());
        }
        self.rest_of_division(other)
    }
    /// The expression as another one times a constant.
    fn multiple(&self) -> (&Self, i64) {
        match self.parts(Mul) {
            Some((a, Constant(times))) => (a, *times),
            _ => (self, 1),
        }
    }
    /// Finds `x - x floordiv y * y`, which is `x mod y`.
    fn rest_of_division(&self, other: &Self) -> Option<Self> {
        let (a, b) = other.parts(Mul)?;
        if b.constant() == Some(-1)
            && let Some((quotient, by)) = a.parts(Mul)
        {
            let (divided, divisor) = quotient.parts(FloorDiv)?;
            if divisor == by && self == divided {
                return Some(self.clone().modulo(by.clone()));
            }
        }
        let (divided, by) = a.parts(FloorDiv)?;
        let positive = by.constant().is_some_and(|by| by > 0);
        if positive && self == divided && by.constant() == b.constant().and_then(i64::checked_neg) {
            return Some(self.clone().modulo(by.clone()));
        }
        let (first, second) = self.parts(Add)?;
        Some(first.clone() + second.simple_add(other)?)
    }
    fn simple_mul(&self, other: &Self) -> Option<Self> {
        if let (Constant(a), Constant(b)) = (self, other) {
            return a.checked_mul(*b).map(Constant);
        }
        if !self.is_symbolic_or_constant() && !other.is_symbolic_or_constant() {
            return None;
        }
        if !other.is_symbolic_or_constant() || matches!(self, Constant(_)) {
            return Some(other.clone() * self.clone());
        }
        match other.constant() {
            Some(1) => return Some(self.clone()),
            Some(0) => return Some(Constant(0)),
            _ => {}
        }
        let (a, last) = self.parts(Mul)?;
        let times = last.constant()?;
        match other.constant() {
            Some(c) => Some(a.clone() * Constant(times.checked_mul(c)?)),
            None => Some(a.clone() * other.clone() * last.clone()),
        }
    }
    /// The quotient, rounded down.
    #[must_use]
    pub fn floor_div(self, other: Self) -> Self {
        self.simple_div(&other, FloorDiv).unwrap_or_else(|| Self::raw(FloorDiv, self, other))
    }
    /// The quotient, rounded up.
    #[must_use]
    pub fn ceil_div(self, other: Self) -> Self {
        self.simple_div(&other, CeilDiv).unwrap_or_else(|| Self::raw(CeilDiv, self, other))
    }
    fn simple_div(&self, other: &Self, op: AffineOp) -> Option<Self> {
        let by = other.constant();
        if self == other && by.is_none_or(|by| by >= 1) {
            return Some(Constant(1));
        }
        let by = by.filter(|&by| by != 0)?;
        if let Constant(value) = self {
            let quotient = value.checked_div(by)?;
            let exact = value % by == 0;
            let positive = (*value < 0) == (by < 0);
            return Some(Constant(match op {
                FloorDiv if !exact && !positive => quotient - 1,
                CeilDiv if !exact && positive => quotient + 1,
                _ => quotient,
            }));
        }
        if by == 1 {
            return Some(self.clone());
        }
        if let Some((a, Constant(times))) = self.parts(Mul)
            && times.checked_rem(by) == Some(0)
        {
            return Some(a.clone() * Constant(times / by));
        }
        let (a, b) = self.parts(Add).filter(|_| op == FloorDiv)?;
        let divides = |part: &Self| part.divisor().checked_rem(by) == Some(0);
        (divides(a) || divides(b)).then(|| {
            let half = |part: &Self| part.clone().floor_div(Constant(by));
            half(a) + half(b)
        })
    }
    /// The rest of the division, which is never negative.
    #[must_use]
    pub fn modulo(self, other: Self) -> Self {
        self.simple_mod(&other).unwrap_or_else(|| Self::raw(Mod, self, other))
    }
    fn simple_mod(&self, other: &Self) -> Option<Self> {
        let by = other.constant();
        if self == other && by.is_none_or(|by| by >= 1) {
            return Some(Constant(0));
        }
        let by = by.filter(|&by| by >= 1)?;
        if let Constant(value) = self {
            return Some(Constant(value.rem_euclid(by)));
        }
        if self.divisor() % by == 0 {
            return Some(Constant(0));
        }
        if let Some((a, b)) = self.parts(Add) {
            if a.divisor() % by == 0 {
                return Some(b.clone().modulo(Constant(by)));
            }
            if b.divisor() % by == 0 {
                return Some(a.clone().modulo(Constant(by)));
            }
        }
        let (a, inner) = self.parts(Mod)?;
        let inner = inner.constant().filter(|&inner| inner >= 1)?;
        (inner % by == 0).then(|| a.clone().modulo(Constant(by)))
    }

    /// The expression with its dimensions and symbols replaced; one without a replacement stays.
    #[must_use]
    pub fn replace(&self, dims: &[Self], symbols: &[Self]) -> Self {
        match self {
            Dim(at) => dims.get(*at as usize).unwrap_or(self).clone(),
            Symbol(at) => symbols.get(*at as usize).unwrap_or(self).clone(),
            Constant(_) => self.clone(),
            Binary(op, both) => {
                let (a, b) = (both.0.replace(dims, symbols), both.1.replace(dims, symbols));
                a.combine(*op, b)
            }
        }
    }
    /// Applies an operation, and simplifies.
    #[must_use]
    pub fn combine(self, op: AffineOp, other: Self) -> Self {
        match op {
            Add => self + other,
            Mul => self * other,
            Mod => self.modulo(other),
            FloorDiv => self.floor_div(other),
            CeilDiv => self.ceil_div(other),
        }
    }
    /// The number of operations, one inside the other. A reader limits it.
    pub(crate) fn depth(&self) -> usize {
        match self {
            Binary(_, both) => 1 + both.0.depth().max(both.1.depth()),
            _ => 0,
        }
    }

    /// Writes the expression. `name` writes a dimension or, with `true`, a symbol.
    pub(crate) fn write(&self, out: &mut String, tight: bool, name: &Name<'_>) {
        match self {
            Symbol(at) => return name(out, *at, true),
            Dim(at) => return name(out, *at, false),
            Constant(value) => return out.push_str(&value.to_string()),
            Binary(..) => {}
        }
        if tight {
            out.push('(');
        }
        self.write_binary(out, name);
        if tight {
            out.push(')');
        }
    }
    fn write_binary(&self, out: &mut String, name: &Name<'_>) {
        let Binary(op, both) = self else { return };
        let (a, b) = &**both;
        let word = match op {
            Add => return Self::write_sum(a, b, out, name),
            Mul if b.constant() == Some(-1) => {
                out.push('-');
                return a.write(out, true, name);
            }
            Mul => " * ",
            Mod => " mod ",
            FloorDiv => " floordiv ",
            CeilDiv => " ceildiv ",
        };
        a.write(out, true, name);
        out.push_str(word);
        b.write(out, true, name);
    }
    /// Writes a sum, as a difference where the second part is negative.
    fn write_sum(a: &Self, b: &Self, out: &mut String, name: &Name<'_>) {
        a.write(out, false, name);
        if let Some((x, Constant(times))) = b.parts(Mul) {
            if *times == -1 {
                out.push_str(" - ");
                return x.write(out, x.parts(Add).is_some(), name);
            }
            if *times < -1 {
                out.push_str(" - ");
                x.write(out, true, name);
                return out.push_str(&format!(" * {}", times.unsigned_abs()));
            }
        }
        match b {
            Constant(value) if *value < 0 => {
                out.push_str(&format!(" - {}", value.unsigned_abs()));
            }
            _ => {
                out.push_str(" + ");
                b.write(out, false, name);
            }
        }
    }
}

type Name<'a> = dyn Fn(&mut String, u32, bool) + 'a;

fn plain_name(out: &mut String, at: u32, symbol: bool) {
    out.push_str(&format!("{}{at}", if symbol { 's' } else { 'd' }));
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl fmt::Display for AffineExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write(&mut out, false, &plain_name);
        f.write_str(&out)
    }
}

/// `(d0, d1)[s0]`: the names that a map or set begins with.
fn write_names(f: &mut fmt::Formatter<'_>, dims: u32, symbols: u32) -> fmt::Result {
    let list = |letter: char, count: u32| {
        (0..count).map(|at| format!("{letter}{at}")).collect::<Vec<_>>().join(", ")
    };
    write!(f, "({})", list('d', dims))?;
    if symbols > 0 { write!(f, "[{}]", list('s', symbols)) } else { Ok(()) }
}

/// A list of expressions of some dimensions and symbols.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AffineMap {
    /// The number of dimensions.
    pub dims: u32,
    /// The number of symbols.
    pub symbols: u32,
    /// The results.
    pub results: Box<[AffineExpr]>,
}

impl AffineMap {
    /// The map that gives back its `dims` dimensions.
    #[must_use]
    pub fn identity(dims: u32) -> Self {
        Self { dims, symbols: 0, results: (0..dims).map(Dim).collect() }
    }
    /// Whether the map gives back its dimensions.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.dims as usize == self.results.len()
            && self.results.iter().zip(0..).all(|(result, at)| *result == Dim(at))
    }
}

impl fmt::Display for AffineMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_names(f, self.dims, self.symbols)?;
        let results: Vec<_> = self.results.iter().map(ToString::to_string).collect();
        write!(f, " -> ({})", results.join(", "))
    }
}

/// The points at which every constraint holds.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct IntegerSet {
    /// The number of dimensions.
    pub dims: u32,
    /// The number of symbols.
    pub symbols: u32,
    /// Each expression has to be zero, if `true`, or else at least zero.
    pub constraints: Box<[(AffineExpr, bool)]>,
}

impl fmt::Display for IntegerSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_names(f, self.dims, self.symbols)?;
        let one = |(expr, equal): &(AffineExpr, bool)| {
            format!("{expr} {} 0", if *equal { "==" } else { ">=" })
        };
        let constraints: Vec<_> = self.constraints.iter().map(one).collect();
        write!(f, " : ({})", constraints.join(", "))
    }
}
impl std::ops::Add for AffineExpr {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        self.simple_add(&other).unwrap_or_else(|| Self::ordered(Add, self, other))
    }
}
impl std::ops::Sub for AffineExpr {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self + other * Constant(-1)
    }
}
impl std::ops::Mul for AffineExpr {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        self.simple_mul(&other).unwrap_or_else(|| Self::ordered(Mul, self, other))
    }
}
