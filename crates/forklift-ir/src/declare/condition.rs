//! Conditions on types and attributes, as declarations write them:
//! `signless & !width(0) | index | value_semantics & element(index)`.
//!
//! `!` binds tightest, then `&`, then `|`. Most words test the type or attribute itself. `element`,
//! `each`, `value` and `of_type` test the element type of a shaped type, all the items of an array
//! or a tuple, the type in a type attribute, and the type of an attribute's value.

use logos::Logos;

use super::tokens::Tokens;
use crate::affine::AffineExpr;
use crate::context::Context;
use crate::data::{Attr, AttrData, DYNAMIC, Sign, Type, TypeData};
use crate::dialect::{Dialect, ParamDef};
use crate::float::FloatKind;

/// What a condition is tested on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subject {
    /// A type.
    Type(Type),
    /// An attribute.
    Attr(Attr),
}

/// A condition on a type or an attribute.
#[derive(Clone, PartialEq, Debug)]
pub enum Condition {
    /// Holds if the other doesn't.
    Not(Box<Self>),
    /// Holds if each does.
    All(Vec<Self>),
    /// Holds if one does.
    OneOf(Vec<Self>),
    /// About the element type of a shaped type.
    Element(Box<Self>),
    /// About each item of an array or a tuple.
    Each(Box<Self>),
    /// About the type in a type attribute.
    Value(Box<Self>),
    /// About the type of an attribute's value.
    OfType(Box<Self>),
    /// A shaped type with these sizes, written as `shape(4x8)`.
    Shape(Vec<i64>),
    /// A declared type or attribute, such as `llvm.ptr`.
    Declared(String, String),
    /// A declared type or attribute that answers an interface.
    Interface(String),
    /// An integer attribute with the value of one of an enum's cases. The cases are looked up in the
    /// declarations of the dialect.
    Enum(String),
    /// A word with a number.
    Number(Measure, i64),
    /// A word alone.
    Plain(Kind),
}

/// Declares the words of an enum.
macro_rules! words {
    ($(#[$doc:meta])* $name:ident { $($(#[$case_doc:meta])* $case:ident = $word:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($(#[$case_doc])* $case,)* }
        impl $name {
            fn from_word(word: &str) -> Option<Self> {
                match word { $($word => Some(Self::$case),)* _ => None }
            }
        }
    };
}

words! {
    /// A test that compares a number.
    Measure {
        /// The width of an integer type of any sign.
        Width = "width",
        /// The width of a signless integer type.
        Signless = "signless",
        /// The number of dimensions.
        Rank = "rank",
        /// The least number of dimensions.
        LeastRank = "least_rank",
        /// The least value of an integer attribute.
        Min = "min",
        /// The largest value of an integer attribute.
        Max = "max",
        /// The number of items in an array.
        Count = "count",
    }
}

words! {
    /// A test of what a type or an attribute is.
    Kind {
        /// Everything.
        Any = "any",
        /// The `token` type.
        Token = "token",
        /// The `none` type.
        None = "none",
        /// The `index` type.
        Index = "index",
        /// An integer type, or an integer attribute.
        Integer = "integer",
        /// `i8`, not `si8`.
        Signless = "signless",
        /// `si8`
        Signed = "signed",
        /// `ui8`
        Unsigned = "unsigned",
        /// A float type, or a float attribute.
        Float = "float",
        /// `f32`
        F32 = "f32",
        /// `f64`
        F64 = "f64",
        /// A complex type.
        Complex = "complex",
        /// A tuple type.
        Tuple = "tuple",
        /// A function type.
        Function = "function",
        /// A vector.
        Vector = "vector",
        /// A tensor of any kind.
        Tensor = "tensor",
        /// A tensor with a known number of dimensions.
        RankedTensor = "ranked_tensor",
        /// A tensor without one.
        UnrankedTensor = "unranked_tensor",
        /// A memref with a known number of dimensions.
        MemRef = "memref",
        /// A memref without one.
        UnrankedMemRef = "unranked_memref",
        /// A type with elements.
        Shaped = "shaped",
        /// A shaped type that is a value of its own: a vector or a tensor.
        ValueSemantics = "value_semantics",
        /// A shaped type with a known number of dimensions.
        Ranked = "ranked",
        /// A shaped type whose sizes are all known.
        StaticShape = "static_shape",
        /// A memref whose layout is an offset and a stride for each dimension.
        Strided = "strided",
        /// A string attribute.
        String = "string",
        /// The `unit` attribute.
        Unit = "unit",
        /// `true` or `false`.
        Bool = "bool",
        /// A dictionary.
        Dict = "dict",
        /// An array of attributes.
        Array = "array",
        /// `array<i1: ...>`
        DenseI1 = "bools",
        /// `array<i8: ...>`
        DenseI8 = "i8s",
        /// `array<i16: ...>`
        DenseI16 = "i16s",
        /// `array<i32: ...>`
        DenseI32 = "i32s",
        /// `array<i64: ...>`
        DenseI64 = "i64s",
        /// `array<f32: ...>`
        DenseF32 = "f32s",
        /// `array<f64: ...>`
        DenseF64 = "f64s",
        /// An `array<i8: ...>` or the like whose numbers are all above 0.
        AllPositive = "all_positive",
        /// One whose numbers are all 0 or above.
        NoneNegative = "none_negative",
        /// One whose numbers don't go down.
        Sorted = "sorted",
        /// One where no two numbers in a row are the same.
        NoRepeats = "no_repeats",
        /// The elements of a vector or tensor.
        Elements = "elements",
        /// Elements that are integers.
        IntElements = "int_elements",
        /// Elements that are floats.
        FloatElements = "float_elements",
        /// Elements that are texts.
        StringElements = "string_elements",
        /// A reference to a symbol, perhaps through others.
        Symbol = "symbol",
        /// A reference to a symbol by its name alone.
        FlatSymbol = "flat_symbol",
        /// A type as an attribute.
        TypeAttr = "type_attr",
        /// An affine map.
        Map = "map",
        /// An attribute whose value has a type.
        Typed = "typed",
        /// A location.
        Location = "location",
        /// An integer attribute above 0.
        Positive = "positive",
        /// An integer attribute that is a power of two.
        PowerOfTwo = "power_of_two",
    }
}

impl Condition {
    /// Always holds.
    pub const ANY: Self = Self::Plain(Kind::Any);

    /// Reads a condition.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut reader = ConditionReader { tokens: Tokens::new(text), depth: 0 };
        let condition = reader.one_of()?;
        match reader.tokens.rest() {
            "" => Ok(condition),
            rest => Err(format!("expected '&', '|' or the end of the condition before '{rest}'")),
        }
    }
    /// What MLIR calls the kind of type for which it holds, if there is one such kind.
    pub(crate) fn type_name(&self) -> Option<String> {
        let kind = match self {
            Self::Declared(dialect, name) => return Some(format!("{dialect}.{name}")),
            Self::Plain(kind) => kind,
            _ => return None,
        };
        let name = match kind {
            Kind::Token => "token",
            Kind::None => "none",
            Kind::Index => "index",
            Kind::Integer => "integer",
            Kind::Complex => "complex",
            Kind::Tuple => "tuple",
            Kind::Function => "function",
            Kind::Vector => "vector",
            Kind::RankedTensor => "tensor",
            Kind::UnrankedTensor => "unranked_tensor",
            Kind::MemRef => "memref",
            Kind::UnrankedMemRef => "unranked_memref",
            _ => return None,
        };
        Some(format!("builtin.{name}"))
    }
    /// Whether it holds. `cases` tells whether a number is a case of an enum.
    pub fn holds(
        &self,
        cx: &Context,
        subject: Subject,
        cases: &dyn Fn(&str, Attr) -> bool,
    ) -> bool {
        match (self, subject) {
            (Self::Not(inner), _) => !inner.holds(cx, subject, cases),
            (Self::All(parts), _) => parts.iter().all(|part| part.holds(cx, subject, cases)),
            (Self::OneOf(parts), _) => parts.iter().any(|part| part.holds(cx, subject, cases)),
            (Self::Declared(dialect, name), _) => declared(cx, subject)
                .is_some_and(|(of, def)| of.name == *dialect && def.name == *name),
            (Self::Interface(name), _) => has_interface(cx, subject, name),
            (Self::Number(measure, number), _) => measures(cx, subject, *measure, *number),
            (_, Subject::Type(ty)) => self.holds_for_type(cx, ty, cases),
            (_, Subject::Attr(attr)) => self.holds_for_attr(cx, attr, cases),
        }
    }
    fn holds_for_type(&self, cx: &Context, ty: Type, cases: &dyn Fn(&str, Attr) -> bool) -> bool {
        match self {
            Self::Element(inner) => {
                cx.element_type(ty).is_some_and(|ty| inner.holds(cx, Subject::Type(ty), cases))
            }
            Self::Each(inner) => match cx.type_data(ty) {
                TypeData::Tuple(types) => {
                    types.iter().all(|&ty| inner.holds(cx, Subject::Type(ty), cases))
                }
                _ => false,
            },
            Self::Shape(sizes) => cx.shape(ty) == Some(sizes),
            Self::Plain(kind) => is_type(cx, ty, *kind),
            // The others are about attributes.
            _ => false,
        }
    }
    fn holds_for_attr(&self, cx: &Context, attr: Attr, cases: &dyn Fn(&str, Attr) -> bool) -> bool {
        let is_of = |inner: &Self, ty: Option<Type>| {
            ty.is_some_and(|ty| inner.holds(cx, Subject::Type(ty), cases))
        };
        match self {
            Self::Each(inner) => cx.as_array(attr).is_some_and(|items| {
                items.iter().all(|&item| inner.holds(cx, Subject::Attr(item), cases))
            }),
            Self::Value(inner) => is_of(inner, cx.as_type(attr)),
            Self::OfType(inner) => is_of(inner, cx.attr_type(attr)),
            Self::Enum(name) => cases(name, attr),
            Self::Plain(kind) => is_attr(cx, attr, *kind),
            // The others are about types.
            _ => false,
        }
    }
}

/// The declaration of a type or attribute of a dialect.
fn declared(cx: &Context, subject: Subject) -> Option<(&Dialect, &ParamDef)> {
    match subject {
        Subject::Type(ty) => match cx.type_data(ty) {
            TypeData::Dialect { definition, .. } => Some(cx.type_def(*definition)),
            _ => None,
        },
        Subject::Attr(attr) => match cx.attr_data(attr) {
            AttrData::Dialect { definition, .. } => Some(cx.attr_def(*definition)),
            _ => None,
        },
    }
}

/// Whether it has an interface. Something of a dialect that isn't here may have any.
fn has_interface(cx: &Context, subject: Subject, name: &String) -> bool {
    let is_unknown = match subject {
        Subject::Type(ty) => matches!(cx.type_data(ty), TypeData::Opaque { .. }),
        Subject::Attr(attr) => matches!(cx.attr_data(attr), AttrData::Opaque { .. }),
    };
    is_unknown || declared(cx, subject).is_some_and(|(_, def)| def.interfaces.contains(name))
}

fn measures(cx: &Context, subject: Subject, measure: Measure, number: i64) -> bool {
    match subject {
        Subject::Type(ty) => match (measure, cx.type_data(ty)) {
            (Measure::Width, TypeData::Integer { width, .. })
            | (Measure::Signless, TypeData::Integer { width, sign: Sign::None }) => {
                i64::from(*width) == number
            }
            (Measure::Rank, _) => cx.shape(ty).is_some_and(|shape| shape.len() as i64 == number),
            (Measure::LeastRank, _) => {
                cx.shape(ty).is_some_and(|shape| shape.len() as i64 >= number)
            }
            _ => false,
        },
        Subject::Attr(attr) => match measure {
            Measure::Min => cx.as_i64(attr).is_some_and(|value| value >= number),
            Measure::Max => cx.as_i64(attr).is_some_and(|value| value <= number),
            Measure::Count => cx.as_array(attr).is_some_and(|items| items.len() as i64 == number),
            Measure::Width | Measure::Signless => {
                matches!(cx.attr_data(attr), AttrData::Integer { .. })
                    && cx
                        .attr_type(attr)
                        .is_some_and(|ty| measures(cx, Subject::Type(ty), measure, number))
            }
            Measure::Rank | Measure::LeastRank => false,
        },
    }
}

fn is_type(cx: &Context, ty: Type, kind: Kind) -> bool {
    use TypeData as T;
    let data = cx.type_data(ty);
    match kind {
        Kind::Any => true,
        Kind::Token => ty == Type::TOKEN,
        Kind::None => ty == Type::NONE,
        Kind::Index => ty == Type::INDEX,
        Kind::Integer => matches!(data, T::Integer { .. }),
        Kind::Signless => matches!(data, T::Integer { sign: Sign::None, .. }),
        Kind::Signed => matches!(data, T::Integer { sign: Sign::Signed, .. }),
        Kind::Unsigned => matches!(data, T::Integer { sign: Sign::Unsigned, .. }),
        Kind::Float => matches!(data, T::Float(_)),
        Kind::F32 => matches!(data, T::Float(FloatKind::F32)),
        Kind::F64 => ty == Type::F64,
        Kind::Complex => matches!(data, T::Complex(_)),
        Kind::Tuple => matches!(data, T::Tuple(_)),
        Kind::Function => matches!(data, T::Function { .. }),
        Kind::Vector => matches!(data, T::Vector { .. }),
        Kind::Tensor => matches!(data, T::Tensor { .. } | T::UnrankedTensor { .. }),
        Kind::RankedTensor => matches!(data, T::Tensor { .. }),
        Kind::UnrankedTensor => matches!(data, T::UnrankedTensor { .. }),
        Kind::MemRef => matches!(data, T::MemRef { .. }),
        Kind::UnrankedMemRef => matches!(data, T::UnrankedMemRef { .. }),
        Kind::Shaped => cx.element_type(ty).is_some(),
        Kind::ValueSemantics => {
            matches!(data, T::Vector { .. } | T::Tensor { .. } | T::UnrankedTensor { .. })
        }
        Kind::Ranked => cx.shape(ty).is_some(),
        Kind::StaticShape => cx.shape(ty).is_some_and(|shape| !shape.contains(&DYNAMIC)),
        Kind::Strided => matches!(data, T::MemRef { layout, .. } if is_strided(cx, *layout)),
        _ => false,
    }
}

/// Whether a layout is an offset and a stride for each dimension.
fn is_strided(cx: &Context, layout: Attr) -> bool {
    fn is_linear(expr: &AffineExpr) -> bool {
        use crate::affine::AffineOp;
        match expr {
            AffineExpr::Binary(AffineOp::Add, sides) => is_linear(&sides.0) && is_linear(&sides.1),
            AffineExpr::Binary(AffineOp::Mul, sides) => {
                matches!(sides.0, AffineExpr::Dim(_)) && sides.1.is_symbolic_or_constant()
            }
            AffineExpr::Dim(_) => true,
            other => other.is_symbolic_or_constant(),
        }
    }
    match cx.attr_data(layout) {
        AttrData::Strided { .. } => true,
        AttrData::Map(map) => match &map.results[..] {
            [only] => is_linear(only),
            _ => map.is_identity(),
        },
        _ => false,
    }
}

fn is_attr(cx: &Context, attr: Attr, kind: Kind) -> bool {
    use AttrData as A;
    let data = cx.attr_data(attr);
    let numbers = |ty: Type| matches!(data, A::DenseArray { element, .. } if *element == ty);
    let dense_of = |float: bool| {
        let A::Dense { ty, .. } = data else { return false };
        matches!(cx.type_data(cx.scalar_type(*ty)), TypeData::Float(_)) == float
    };
    match kind {
        Kind::Any => true,
        Kind::Integer => matches!(data, A::Integer { .. }),
        Kind::Float => matches!(data, A::Float { .. }),
        Kind::Index => matches!(data, A::Integer { ty: Type::INDEX, .. }),
        Kind::String => matches!(data, A::String { .. }),
        Kind::Unit => attr == Attr::UNIT,
        Kind::Bool => attr == Attr::TRUE || attr == Attr::FALSE,
        Kind::Dict => matches!(data, A::Dict(_)),
        Kind::Array => matches!(data, A::Array(_)),
        Kind::DenseI1 => numbers(Type::I1),
        Kind::DenseI8 => numbers(cx.int_type(8)),
        Kind::DenseI16 => numbers(cx.int_type(16)),
        Kind::DenseI32 => numbers(Type::I32),
        Kind::DenseI64 => numbers(Type::I64),
        Kind::DenseF32 => numbers(cx.float_type(FloatKind::F32)),
        Kind::DenseF64 => numbers(Type::F64),
        Kind::Elements => matches!(
            data,
            A::Dense { .. } | A::DenseStrings { .. } | A::Sparse { .. } | A::Resource { .. }
        ),
        Kind::IntElements => dense_of(false),
        Kind::FloatElements => dense_of(true),
        Kind::StringElements => matches!(data, A::DenseStrings { .. }),
        Kind::AllPositive | Kind::NoneNegative | Kind::Sorted | Kind::NoRepeats => {
            has_numbers(cx, attr, kind)
        }
        Kind::Symbol => matches!(data, A::Symbol { .. }),
        Kind::FlatSymbol => matches!(data, A::Symbol { nested, .. } if nested.is_empty()),
        Kind::TypeAttr => matches!(data, A::Type(_)),
        Kind::Map => matches!(data, A::Map(_)),
        Kind::Typed => cx.attr_type(attr).is_some(),
        Kind::Location => matches!(data, A::Location(_)),
        Kind::Positive => {
            cx.as_int(attr).is_some_and(|value| !value.is_negative() && !value.is_zero())
        }
        Kind::PowerOfTwo => cx.as_int(attr).is_some_and(|value| value.unsigned().count_ones() == 1),
        _ => false,
    }
}

/// Whether the numbers in an attribute are as a word says.
fn has_numbers(cx: &Context, attr: Attr, kind: Kind) -> bool {
    let floats = cx.as_floats(attr).map(|numbers| of_numbers(&numbers, kind));
    let ints = || cx.as_ints(attr).map(|numbers| of_numbers(&numbers, kind));
    floats.or_else(ints).unwrap_or(false)
}

fn of_numbers<T: PartialOrd + Default>(numbers: &[T], kind: Kind) -> bool {
    let zero = T::default();
    match kind {
        Kind::AllPositive => numbers.iter().all(|number| *number > zero),
        Kind::NoneNegative => numbers.iter().all(|number| *number >= zero),
        Kind::Sorted => numbers.is_sorted(),
        _ => numbers.windows(2).all(|pair| pair[0] != pair[1]),
    }
}

/// How deep parentheses can go in a condition.
const MAX_DEPTH: usize = 50;

#[derive(Logos, Clone, Copy, PartialEq, Debug)]
#[logos(skip r"\s+")]
enum Token<'a> {
    #[token("(")]
    Open,
    #[token(")")]
    Close,
    #[token("|")]
    Or,
    #[token("&")]
    And,
    #[token("!")]
    Not,
    #[regex("[A-Za-z0-9_.-]+")]
    Word(&'a str),
}

struct ConditionReader<'a> {
    tokens: Tokens<'a, Token<'a>>,
    depth: usize,
}

impl<'a> ConditionReader<'a> {
    /// The next word, or nothing if something else comes next.
    fn word(&mut self) -> &'a str {
        let Some(Ok(Token::Word(word))) = self.tokens.peek() else { return "" };
        self.tokens.skip();
        word
    }
    fn one_of(&mut self) -> Result<Condition, String> {
        let mut parts = vec![self.all()?];
        while self.tokens.accept(Token::Or) {
            parts.push(self.all()?);
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { Condition::OneOf(parts) })
    }
    fn all(&mut self) -> Result<Condition, String> {
        let mut parts = vec![self.single()?];
        while self.tokens.accept(Token::And) {
            parts.push(self.single()?);
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { Condition::All(parts) })
    }
    fn single(&mut self) -> Result<Condition, String> {
        if self.depth == MAX_DEPTH {
            return Err("the condition is nested too deep".to_owned());
        }
        self.depth += 1;
        let condition = if self.tokens.accept(Token::Not) {
            Condition::Not(Box::new(self.single()?))
        } else if self.tokens.peek() == Some(Ok(Token::Open)) {
            self.bracketed(Self::one_of)?
        } else {
            self.test()?
        };
        self.depth -= 1;
        Ok(condition)
    }
    fn bracketed<T>(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        if !self.tokens.accept(Token::Open) {
            return Err(format!("expected '(' before '{}'", self.tokens.rest()));
        }
        let inner = inner(self)?;
        let is_closed = self.tokens.accept(Token::Close);
        if is_closed { Ok(inner) } else { Err("expected ')'".to_owned()) }
    }
    fn test(&mut self) -> Result<Condition, String> {
        let word = self.word();
        let nested = |reader: &mut Self| reader.bracketed(Self::one_of).map(Box::new);
        match word {
            "element" => Ok(Condition::Element(nested(self)?)),
            "each" => Ok(Condition::Each(nested(self)?)),
            "value" => Ok(Condition::Value(nested(self)?)),
            "of_type" => Ok(Condition::OfType(nested(self)?)),
            "shape" => self.bracketed(|r| {
                let sizes = r.word();
                let size = |text: &str| text.parse().map_err(|_| format!("'{text}' is not a size"));
                sizes.split('x').map(size).collect::<Result<_, _>>().map(Condition::Shape)
            }),
            "enum" => self.bracketed(|r| Ok(Condition::Enum(r.word().to_owned()))),
            "interface" => self.bracketed(|r| Ok(Condition::Interface(r.word().to_owned()))),
            "is" => self.bracketed(|r| {
                let name = r.word();
                let (dialect, name) = name.split_once('.').ok_or("expected dialect.name")?;
                Ok(Condition::Declared(dialect.to_owned(), name.to_owned()))
            }),
            _ => self.word_test(word),
        }
    }
    fn word_test(&mut self, word: &str) -> Result<Condition, String> {
        if self.tokens.peek() == Some(Ok(Token::Open)) {
            let measure =
                Measure::from_word(word).ok_or_else(|| format!("'{word}' takes no number"))?;
            let number = self.bracketed(|r| Ok(r.word()))?;
            let number = number.parse().map_err(|_| format!("'{number}' is not a number"))?;
            return Ok(Condition::Number(measure, number));
        }
        let kind = Kind::from_word(word);
        kind.map(Condition::Plain).ok_or_else(|| format!("unknown condition '{word}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{parse_attr, parse_type};

    fn holds(condition: &str, on: &str, is_type: bool) -> bool {
        let cx = Context::new(Vec::new()).with_unregistered(true);
        let subject = if is_type {
            Subject::Type(parse_type(&cx, on).expect("a type"))
        } else {
            Subject::Attr(parse_attr(&cx, on).expect("an attribute"))
        };
        let below_three = |_: &str, attr| cx.as_i64(attr).is_some_and(|value| value < 3);
        Condition::parse(condition).expect("a condition").holds(&cx, subject, &below_three)
    }

    #[test]
    fn of_types() {
        let like = "signless & !width(0) | index | value_semantics & element(signless | index)";
        for (ty, expected) in [
            ("i32", true),
            ("i0", false),
            ("si32", false),
            ("index", true),
            ("vector<2xindex>", true),
            ("tensor<*xi8>", true),
            ("tensor<2xf32>", false),
            ("memref<2xi8>", false),
        ] {
            assert_eq!(holds(like, ty, true), expected, "{ty}");
        }
        assert!(holds("memref & strided", "memref<2x3xi8, strided<[?, 1], offset: 4>>", true));
        let map = "memref<2x3xi8, affine_map<(d0, d1)[s0] -> (d0 * s0 + d1 + 4)>>";
        assert!(holds("strided", map, true));
        assert!(!holds("strided", "memref<4xi8, affine_map<(d0) -> (d0 mod 2)>>", true));
        assert!(holds("ranked & rank(1) & !static_shape", "memref<?xi8>", true));
        assert!(holds("least_rank(1)", "memref<2x3xi8>", true));
        assert!(!holds("least_rank(1)", "memref<i8>", true));
        assert!(!holds("least_rank(1)", "memref<*xi8>", true));
        assert!(holds("tuple & each(f32)", "tuple<f32, f32>", true));
        assert!(!holds("tuple & each(f32)", "tuple<f32, f64>", true));
        assert!(holds("shape(4x8)", "tensor<4x8xf64>", true));
        assert!(!holds("shape(4x8)", "tensor<4xf64>", true));
    }

    #[test]
    fn of_attributes() {
        for (condition, attr, expected) in [
            ("integer & signless(32) & positive", "4 : i32", true),
            ("integer & signless(32) & positive", "4", false),
            ("min(0) & max(3)", "3", true),
            ("min(0) & max(3)", "-1", false),
            ("power_of_two", "12", false),
            ("array & each(string)", "[\"a\", 1]", false),
            ("count(2)", "[1, 2]", true),
            ("count(2)", "[1]", false),
            ("value(function)", "() -> ()", true),
            ("flat_symbol", "@a::@b", false),
            ("i32s", "array<i32: 1>", true),
            ("int_elements", "dense<1.0> : tensor<1xf32>", false),
            ("of_type(element(f32) & shape(2))", "dense<1.0> : tensor<2xf32>", true),
            ("of_type(element(f32) & shape(2))", "dense<1.0> : tensor<2xf64>", false),
            ("of_type(unsigned)", "1 : ui8", true),
            ("string_elements", "dense<\"a\"> : tensor<2x!t.s>", true),
            ("all_positive", "array<i8: 1, 0>", false),
            ("all_positive", "array<f32: 1.0, 0.5>", true),
            ("none_negative", "array<i64: 1, 0>", true),
            ("none_negative", "array<f64: -0.5>", false),
            ("sorted", "array<i16: 1, 1, 2>", true),
            ("sorted & no_repeats", "array<i16: 1, 1, 2>", false),
            ("no_repeats", "array<i16: 1, 2, 1>", true),
            ("enum(Small)", "2", true),
            ("enum(Small)", "3", false),
        ] {
            assert_eq!(holds(condition, attr, false), expected, "{condition} of {attr}");
        }
    }

    #[test]
    fn mistakes() {
        for (text, error) in [
            ("sign", "unknown condition 'sign'"),
            ("(index", "expected ')'"),
            ("index index", "expected '&', '|' or the end of the condition before 'index'"),
            ("rank(x)", "'x' is not a number"),
            ("vector(1)", "'vector' takes no number"),
            ("shape(4xa)", "'a' is not a size"),
        ] {
            assert_eq!(Condition::parse(text), Err(error.to_owned()));
        }
        assert!(Condition::parse(&"!".repeat(100_000)).is_err());
    }
}
